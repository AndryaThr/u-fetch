//! Projet SoapUI (plan 46), en un fichier ou composite. Interfaces → requêtes SOAP
//! et `specs/` ; cas de test → automatisations : assertions, propriétés,
//! transferts et pauses. Le reste est signalé dans le rapport.

use std::collections::{BTreeMap, HashMap};

use serde_json::{Value, json};
use uf_model::CoreError;
use uf_model::automation::{
    Automation, Defaults, ExtractFrom, Extractor, Inline, Input as Given, OnError, Step,
};
use uf_model::collection::{
    AuthConfig, KeyValue, PasswordType, Scripts, SoapAddressing, SoapRequest, SoapSecurity,
    SoapVersion,
};
use uf_model::expect::Expect;
use uf_model::node::{Map, Node};
use uf_model::record::{FromNode, Named};
use uf_model::slug::{slugify, unique};
use uf_soap::wsdl::Wsdl;
use uf_soap::xml::{self, Child, Element, QName};
use uf_soap::xpath;

use crate::ir::{Format, Ids, Import, ImportItem, Input, Note, folder, invalid, kv};
use crate::wsdl::{self, URL, options, soap_version};

const NS: &str = "http://eviware.com/soapui/config";
const XSI: &str = "http://www.w3.org/2001/XMLSchema-instance";
/// Réglage qui porte les headers d'une requête.
const HEADERS: &str = "com.eviware.soapui.impl.wsdl.WsdlRequest@request-headers";
const TIME_TO_LIVE: &str = "com.eviware.soapui.impl.wsdl.WsdlRequest@wss-time-to-live";
/// Identifiants inversés dans SoapUI : « SOAP Fault Assertion » vérifie l'absence
/// de Fault.
const NO_FAULT: &str = "SOAP Fault Assertion";
const FAULT: &str = "Not SOAP Fault Assertion";
/// Fichier d'un dossier de projet composite, et ordre de ses voisins.
pub const COMPOSITE: &str = "settings.xml";
pub const COMPOSITE_ORDER: &str = "element.order";

pub fn detect(text: &str) -> bool {
    text.starts_with('<') && text.contains(NS) && text.contains("soapui-project")
}

fn con<'a>(element: &'a Element, name: &str) -> impl Iterator<Item = &'a Element> {
    element.elements().filter(move |e| e.name.local == name)
}

fn first<'a>(element: &'a Element, name: &str) -> Option<&'a Element> {
    element.elements().find(|e| e.name.local == name)
}

/// Texte de l'enfant `name`, vide s'il manque ou vaut `xsi:nil`.
fn text(element: &Element, name: &str) -> String {
    first(element, name).map_or(String::new(), |e| e.text())
}

fn name_of(element: &Element) -> String {
    element.attr("name").unwrap_or_default().to_owned()
}

fn disabled(element: &Element) -> bool {
    element.attr("disabled") == Some("true")
}

/// Assemble un projet composite : chaque dossier est l'élément de son
/// `settings.xml`, et ses voisins en sont les enfants, dans `element.order`.
fn assemble(
    dir: &str,
    mut own: Element,
    files: &BTreeMap<String, Vec<u8>>,
) -> Result<Element, CoreError> {
    let order: Vec<String> = files
        .get(&format!("{dir}{COMPOSITE_ORDER}"))
        .map(|bytes| xml::decode(bytes).lines().map(str::to_owned).collect())
        .unwrap_or_default();
    let mut names: Vec<&str> = files
        .keys()
        .filter_map(|path| path.strip_prefix(dir))
        .map(|rest| rest.split('/').next().unwrap_or(rest))
        .filter(|name| *name != COMPOSITE)
        .collect();
    names.dedup();
    let rank = |name: &str| order.iter().position(|o| o.trim() == name);
    names.sort_by_key(|name| rank(name).unwrap_or(usize::MAX));
    for name in names {
        let path = format!("{dir}{name}");
        let child = if let Some(bytes) = files.get(&path) {
            if !name.ends_with(".xml") {
                continue;
            }
            xml::parse(&xml::decode(bytes))?
        } else {
            let inside = format!("{path}/");
            let Some(bytes) = files.get(&format!("{inside}{COMPOSITE}")) else {
                continue;
            };
            assemble(&inside, xml::parse(&xml::decode(bytes))?, files)?
        };
        own.children.push(Child::Element(child));
    }
    Ok(own)
}

pub fn import(input: &Input, ids: Ids<'_>) -> Result<Import, CoreError> {
    let mut root = xml::parse(&xml::decode(&input.bytes))?;
    if !root.is(NS, "soapui-project") {
        return Err(invalid("soapui", "soapui-project"));
    }
    if first(&root, "encryptedContent").is_some_and(|e| !e.text().trim().is_empty()) {
        return Err(CoreError::new("import-soapui-encrypted"));
    }
    if root.attr("compositeProjectFormat").is_some() && input.name == COMPOSITE {
        root = assemble("", root, &input.files)?;
    }
    let name = Some(name_of(&root)).filter(|n| !n.is_empty());
    let mut reader = Reader {
        out: Import::new(Format::Soapui, name.unwrap_or("SoapUI".to_owned()), ids()),
        ids,
        interfaces: HashMap::new(),
    };
    reader.project(&root);
    let mut out = reader.out;
    out.report.imported = u32::try_from(out.requests()).unwrap_or(u32::MAX);
    Ok(out)
}

/// Interface SOAP importée, pour les étapes de test qui la citent.
struct Interface {
    version: SoapVersion,
    /// WSDL rangé dans la collection.
    wsdl: Option<(Wsdl, String)>,
    /// `soapAction` par opération.
    actions: HashMap<String, String>,
}

struct Reader<'i> {
    out: Import,
    ids: Ids<'i>,
    interfaces: HashMap<String, Interface>,
}

/// Propriétés `<con:properties>` d'un élément.
fn properties(element: &Element) -> Vec<(String, String)> {
    first(element, "properties")
        .into_iter()
        .flat_map(|list| con(list, "property"))
        .map(|p| (text(p, "name"), text(p, "value")))
        .collect()
}

/// `declare namespace p='uri';` en tête d'un XPath SoapUI, puis l'expression.
/// `None` : l'expression n'est pas du XPath 1.0.
fn split_path(source: &str) -> Option<(Vec<(String, String)>, String)> {
    let mut rest = source.trim();
    let mut namespaces = Vec::new();
    while let Some(after) = rest.strip_prefix("declare namespace") {
        let (prefix, after) = after.split_once('=')?;
        let after = after.trim_start();
        let quote = after.chars().next().filter(|c| matches!(c, '\'' | '"'))?;
        let (uri, after) = after[1..].split_once(quote)?;
        namespaces.push((prefix.trim().to_owned(), uri.to_owned()));
        rest = after.trim_start().trim_start_matches(';').trim_start();
    }
    xpath::check(&expand(rest, &mut |_| Some("1".to_owned()))).ok()?;
    Some((namespaces, rest.to_owned()))
}

/// Littéral JavaScript.
fn js(text: &str) -> String {
    Value::from(text).to_string()
}

impl Reader<'_> {
    fn ignore(&mut self, location: &str, code: &str, name: &str) {
        let note = Note::new(location, code).arg("name", name);
        if !self.out.report.ignored.contains(&note) {
            self.out.report.ignored.push(note);
        }
    }

    fn project(&mut self, root: &Element) {
        let docs = text(root, "description");
        self.out.root.docs = Some(docs).filter(|d| !d.trim().is_empty());
        for (name, value) in properties(root) {
            let value = self.project_text(&self.out.name.clone(), &value);
            self.out.root.variables.push(kv(name, value));
        }
        for interface in con(root, "interface") {
            self.interface(interface);
        }
        for suite in con(root, "testSuite") {
            for case in con(suite, "testCase") {
                self.case(root, suite, case);
            }
        }
        for mock in con(root, "mockService").chain(con(root, "restMockService")) {
            self.ignore(&name_of(mock), "soapui-part", "mock service");
        }
    }

    /// Hors d'un cas de test, seules les propriétés du projet existent.
    fn project_text(&mut self, location: &str, text: &str) -> String {
        let mut lost = Vec::new();
        let out = expand(text, &mut |token| {
            if let Some(name) = token.strip_prefix("#Project#") {
                return Some(format!("{{{{{name}}}}}"));
            }
            let common = common(token);
            if common.is_none() {
                lost.push(token.to_owned());
            }
            common
        });
        for token in lost {
            self.ignore(location, "soapui-expansion", &token);
        }
        out
    }

    fn interface(&mut self, interface: &Element) {
        let name = name_of(interface);
        // Les anciens projets n'ont que des interfaces WSDL, sans `xsi:type`.
        let kind = interface.attr_ns(XSI, "type");
        if kind.is_some_and(|kind| !kind.ends_with("WsdlInterface")) {
            self.ignore(&name, "soapui-part", "REST");
            return;
        }
        let wsdl = self.definition(interface, &name);
        let version = if interface.attr("soapVersion") == Some("1_2") {
            SoapVersion::V12
        } else {
            SoapVersion::V11
        };
        let known = Interface {
            version,
            wsdl,
            actions: con(interface, "operation")
                .map(|o| (name_of(o), o.attr("action").unwrap_or_default().to_owned()))
                .collect(),
        };
        let endpoint = first(interface, "endpoints")
            .and_then(|list| first(list, "endpoint"))
            .map_or(String::new(), |e| e.text().trim().to_owned());
        let endpoint = self.project_text(&name, &endpoint);
        let mut group = folder((self.ids)(), Some(name.clone()));
        group.docs = Some(text(interface, "description")).filter(|d| !d.trim().is_empty());
        group.variables.push(kv(URL, endpoint.as_str()));
        let mut children = Vec::new();
        for operation in con(interface, "operation") {
            let own = name_of(operation);
            let calls: Vec<&Element> = con(operation, "call").collect();
            for call in &calls {
                let title = if calls.len() == 1 {
                    own.clone()
                } else {
                    format!("{own} - {}", name_of(call))
                };
                let location = format!("{name} / {own}");
                let mut request = self.request(call, &known, &own, title, &location);
                request.docs = Some(text(call, "description")).filter(|d| !d.trim().is_empty());
                request.envelope = self.project_text(&location, &request.envelope);
                request.url = self.project_text(&location, &request.url);
                if request.url == endpoint || request.url.is_empty() {
                    request.url = format!("{{{{{URL}}}}}");
                }
                for value in request.headers.iter_mut().filter_map(|h| h.value.as_mut()) {
                    *value = self.project_text(&location, value);
                }
                for assertion in con(call, "assertion") {
                    self.ignore(&location, "soapui-call-assertion", &label(assertion));
                }
                children.push(ImportItem::Soap(request));
            }
        }
        self.out.items.push(ImportItem::Folder {
            folder: group,
            children,
        });
        self.interfaces.insert(name, known);
    }

    /// WSDL et schémas gardés dans le projet.
    fn definition(&mut self, interface: &Element, name: &str) -> Option<(Wsdl, String)> {
        let clean = |url: &str| uf_soap::wsdl::resolve("", &url.trim().replace('\\', "/"));
        let mut root = clean(interface.attr("definition").unwrap_or_default());
        let mut files = BTreeMap::new();
        if let Some(cache) = first(interface, "definitionCache") {
            if let Some(part) = cache.attr("rootPart") {
                root = clean(part);
            }
            for part in con(cache, "part") {
                files.insert(clean(&text(part, "url")), text(part, "content"));
            }
        }
        // Un WSDL absent ou illisible ne prive pas des requêtes du projet.
        let found = files
            .get(&root)
            .is_some_and(|text| !text.trim().is_empty())
            .then(|| wsdl::store(&root, &files, name, &mut self.out).ok())
            .flatten();
        if found.is_none() {
            self.ignore(name, "soapui-no-wsdl", &root);
        }
        found
    }

    /// Requête d'un `<con:call>` ou d'une étape ; les textes gardent leurs `${…}`.
    fn request(
        &mut self,
        source: &Element,
        interface: &Interface,
        operation: &str,
        title: String,
        location: &str,
    ) -> SoapRequest {
        let mut request = SoapRequest::new(
            (self.ids)(),
            title,
            text(source, "endpoint").trim().to_owned(),
            interface.version,
            text(source, "request"),
        );
        let action = interface.actions.get(operation).cloned();
        request.action = action.filter(|a| !a.is_empty());
        let mut service = (String::new(), String::new());
        if let Some((wsdl, path)) = &interface.wsdl {
            request.wsdl = Some(path.clone());
            let ports = wsdl
                .services
                .iter()
                .flat_map(|s| s.ports.iter().map(move |p| (s, p)));
            let found = ports.into_iter().find(|(_, port)| {
                soap_version(port.version) == interface.version
                    && port.operations.iter().any(|o| o.name == operation)
            });
            if let Some((found, port)) = found {
                service = (found.name.clone(), port.name.clone());
            }
        }
        let mut soap = options(&service.0, &service.1, operation);
        let mut timestamp = false;
        for setting in first(source, "settings")
            .into_iter()
            .flat_map(|s| con(s, "setting"))
        {
            let value = setting.text();
            match setting.attr("id").unwrap_or_default() {
                HEADERS => request.headers = headers(&value),
                TIME_TO_LIVE => timestamp = !value.trim().is_empty(),
                id if id.ends_with("@enable-mtom") => soap.mtom = value.trim() == "true",
                _ => {}
            }
        }

        let credentials = first(source, "credentials");
        let credential = |name: &str| credentials.map_or(String::new(), |c| text(c, name));
        let (username, password) = (credential("username"), credential("password"));
        let kind = source.attr("wssPasswordType").unwrap_or_default();
        if !matches!(kind, "" | "None") && !username.is_empty() {
            soap.security = Some(Box::new(SoapSecurity {
                username: Some(username),
                password: Some(password),
                password_type: if kind.ends_with("Digest") {
                    PasswordType::Digest
                } else {
                    PasswordType::Text
                },
                timestamp,
                signature: None,
                encryption: None,
                saml: None,
                extra: Map::new(),
            }));
        } else if !username.is_empty() {
            match credential("authType").as_str() {
                "No Authorization" => {}
                "NTLM" | "SPNEGO/Kerberos" => {
                    self.ignore(location, "auth-unsupported", &credential("authType"));
                }
                _ => request.auth = Some(AuthConfig::Basic { username, password }),
            }
        }
        for reference in ["outgoingWss", "incomingWss"] {
            if source.attr(reference).is_some_and(|r| !r.is_empty()) {
                self.ignore(location, "soapui-part", reference);
            }
        }
        if source.attr("useWsAddressing") == Some("true") {
            let config = first(source, "wsaConfig");
            let given = |name: &str| {
                let value = config.and_then(|c| c.attr(name)).unwrap_or_default();
                (!value.is_empty()).then(|| value.to_owned())
            };
            let auto = config.is_some_and(|c| c.attr("generateMessageId") == Some("true"));
            soap.addressing = Some(SoapAddressing {
                action: given("action"),
                message_id: given("messageID").or(auto.then(|| "auto".to_owned())),
                to: given("to"),
                reply_to: given("replyTo"),
                extra: Map::new(),
            });
        }
        if first(source, "attachment").is_some() {
            self.ignore(location, "soapui-part", "attachment");
        }
        request.soap = Some(soap);
        request
    }

    fn case(&mut self, project: &Element, suite: &Element, case: &Element) {
        let name = format!("{} - {}", name_of(suite), name_of(case));
        if disabled(suite) || disabled(case) {
            self.ignore(&name, "soapui-disabled", &name_of(case));
            return;
        }
        for part in ["loadTest", "securityTest"] {
            if let Some(found) = first(case, part) {
                self.ignore(&name, "soapui-part", &format!("{part} {}", name_of(found)));
            }
        }
        for script in ["setupScript", "tearDownScript"] {
            let given =
                !text(case, script).trim().is_empty() || !text(suite, script).trim().is_empty();
            if given {
                self.ignore(&name, "soapui-part", script);
            }
        }
        let mut flow = Case {
            name: name.clone(),
            scopes: [
                ("#Project#", project),
                ("#TestSuite#", suite),
                ("#TestCase#", case),
            ]
            .into_iter()
            .map(|(scope, element)| (scope.to_owned(), properties(element).into_iter().collect()))
            .collect(),
            bound: HashMap::new(),
            inputs: Vec::new(),
            steps: Vec::new(),
            by_name: HashMap::new(),
            edits: HashMap::new(),
            lost: Vec::new(),
            pause: 0,
        };
        for step in con(case, "testStep") {
            self.step(&mut flow, step);
            let location = format!("{name} / {}", name_of(step));
            for token in std::mem::take(&mut flow.lost) {
                self.ignore(&location, "soapui-expansion", &token);
            }
        }
        if flow.steps.is_empty() {
            return;
        }
        let docs = Some(text(case, "description")).filter(|d| !d.trim().is_empty());
        self.out.automations.push(Automation {
            format: uf_model::collection::FORMAT,
            id: (self.ids)(),
            name,
            docs,
            inputs: flow.inputs,
            defaults: (case.attr("failOnError") == Some("false")).then(|| Defaults {
                delay_ms: None,
                timeout_ms: None,
                connect_timeout_ms: None,
                rate_limit: None,
                on_error: Some(OnError::Continue),
                extra: Map::new(),
            }),
            max_duration_ms: None,
            steps: flow.steps,
            outputs: Vec::new(),
            extra: Map::new(),
        });
    }

    fn step(&mut self, flow: &mut Case, step: &Element) {
        let name = name_of(step);
        if disabled(step) {
            self.ignore(&flow.name, "soapui-disabled", &name);
            return;
        }
        let empty = Element::new(QName::new(NS, "config"));
        let config = first(step, "config").unwrap_or(&empty);
        match step.attr("type").unwrap_or_default() {
            "properties" => {
                let given = properties(config).into_iter().collect();
                flow.scopes.insert(name, given);
            }
            "delay" => {
                let pause = text(config, "delay");
                let pause = if pause.is_empty() {
                    config.text()
                } else {
                    pause
                };
                match pause.trim().parse::<u64>() {
                    Ok(ms) => flow.pause += ms,
                    Err(_) => self.ignore(&flow.name, "soapui-step", &name),
                }
            }
            "transfer" => {
                for transfer in con(config, "transfers").filter(|t| !disabled(t)) {
                    if !self.transfer(flow, transfer) {
                        let own = format!("{name} / {}", text(transfer, "name"));
                        self.ignore(&flow.name, "soapui-transfer", &own);
                    }
                }
            }
            "request" => self.request_step(flow, &name, config),
            other => self.ignore(&flow.name, "soapui-step", &format!("{name} ({other})")),
        }
    }

    fn request_step(&mut self, flow: &mut Case, name: &str, config: &Element) {
        let Some(source) = first(config, "request") else {
            return;
        };
        let (own, operation) = (text(config, "interface"), text(config, "operation"));
        let Some(interface) = self.interfaces.remove(&own) else {
            self.ignore(&flow.name, "soapui-step", name);
            return;
        };
        let location = format!("{} / {name}", flow.name);
        let mut request = self.request(source, &interface, &operation, name.to_owned(), &location);
        self.interfaces.insert(own, interface);
        for (path, value) in flow.edits.remove(name).unwrap_or_default() {
            let changed = match &path {
                None => Some(value),
                Some((namespaces, path)) => {
                    xpath::set_text(path, &request.envelope, namespaces, &value)
                        .ok()
                        .flatten()
                }
            };
            match changed {
                Some(envelope) => request.envelope = envelope,
                None => self.ignore(&location, "soapui-transfer", &path.unwrap_or_default().1),
            }
        }
        request.envelope = flow.expand(&request.envelope);
        let url = flow.expand(&request.url);
        request.url = flow.input(URL, &url);
        for value in request.headers.iter_mut().filter_map(|h| h.value.as_mut()) {
            *value = flow.expand(value);
        }
        let mut texts: Vec<&mut String> = Vec::new();
        if let Some(AuthConfig::Basic { username, password }) = &mut request.auth {
            texts.extend([username, password]);
        }
        let mut soap = request.soap.take().expect("posée par `request`");
        if let Some(security) = &mut soap.security {
            texts.extend(security.username.iter_mut().chain(&mut security.password));
        }
        for text in texts {
            *text = flow.expand(text);
        }
        // SoapUI ne juge que ses assertions : une Fault seule n'est pas un échec.
        soap.accept_fault = true;

        let mut step = empty_step(unique(&slugify(name), |id| {
            flow.steps.iter().any(|step| step.id == id)
        }));
        let pause = std::mem::take(&mut flow.pause);
        step.delay_before_ms = (pause > 0).then_some(pause);
        let mut expect = Expect {
            status: Vec::new(),
            headers: Named::default(),
            max_time_ms: None,
            schema: None,
            extra: Map::new(),
        };
        let mut tests = String::new();
        for assertion in con(source, "assertion").filter(|a| !disabled(a)) {
            let empty = Element::new(QName::new(NS, "configuration"));
            let config = first(assertion, "configuration").unwrap_or(&empty);
            match assertion.attr("type").unwrap_or_default() {
                "Response SLA Assertion" => match text(config, "SLA").trim().parse::<f64>() {
                    Ok(ms) => {
                        expect.max_time_ms = Some(expect.max_time_ms.map_or(ms, |m| m.min(ms)))
                    }
                    Err(_) => self.ignore(&location, "soapui-assertion", &label(assertion)),
                },
                "Schema Compliance" if soap.service.is_some() => soap.validate_response = true,
                kind => {
                    let mut with = Replaced {
                        flow,
                        with: &mut step.with.0,
                    };
                    match check(kind, config, &mut with) {
                        Some(body) => {
                            tests.push_str(&format!(
                                "pm.test({}, () => {{\n{body}}});\n",
                                js(&label(assertion))
                            ));
                        }
                        None => self.ignore(&location, "soapui-assertion", &label(assertion)),
                    }
                }
            }
        }
        request.soap = Some(soap);
        if !tests.is_empty() {
            request.scripts = Some(Scripts {
                pre_request: None,
                post_response: Some(tests),
                dialect: None,
                extra: Map::new(),
            });
        }
        step.expect = (!expect.is_empty()).then_some(expect);
        flow.by_name.insert(name.to_owned(), flow.steps.len());
        step.soap = Some(Inline(request));
        flow.steps.push(step);
    }

    /// `false` si le transfert n'a pas d'équivalent.
    fn transfer(&mut self, flow: &mut Case, transfer: &Element) -> bool {
        let get = |name: &str| text(transfer, name).trim().to_owned();
        if matches!(text(transfer, "type").as_str(), "JSONPATH" | "XQUERY")
            || transfer.attr("useXQuery") == Some("true")
        {
            return false;
        }
        let (step, property, path) = (get("sourceStep"), get("sourceType"), get("sourcePath"));
        let token = if path.is_empty() {
            format!("{step}#{property}")
        } else {
            format!("{step}#{property}#{path}")
        };
        let Some(value) = flow.resolve(&token, &get("name")) else {
            return false;
        };
        let (step, property, path) = (get("targetStep"), get("targetType"), get("targetPath"));
        if flow.scopes.contains_key(&step) && path.is_empty() {
            flow.bound.insert((step, property), value);
            return true;
        }
        if property != "Request" || step.starts_with('#') {
            return false;
        }
        let place = if path.is_empty() {
            None
        } else if let Some(split) = split_path(&path).filter(|(_, path)| !path.contains("${")) {
            Some(split)
        } else {
            return false;
        };
        flow.edits.entry(step).or_default().push((place, value));
        true
    }
}

/// Endroit de l'enveloppe à remplacer (`None` : toute l'enveloppe), et valeur.
type Edit = (Option<(Vec<(String, String)>, String)>, String);

/// Cas de test en cours de traduction, lu dans l'ordre de ses étapes.
struct Case {
    name: String,
    /// Propriétés écrites dans le projet, par portée ou étape « Properties ».
    scopes: HashMap<String, HashMap<String, String>>,
    /// Propriétés remplacées par un transfert.
    bound: HashMap<(String, String), String>,
    inputs: Vec<Given>,
    steps: Vec<Step>,
    by_name: HashMap<String, usize>,
    edits: HashMap<String, Vec<Edit>>,
    /// Expansions sans équivalent.
    lost: Vec<String>,
    /// Pause à prendre avant la prochaine requête.
    pause: u64,
}

impl Case {
    fn expand(&mut self, text: &str) -> String {
        expand(text, &mut |token| self.known(token))
    }

    /// Valeur de `${token}` ; sinon le token est noté, et gardé en texte.
    fn known(&mut self, token: &str) -> Option<String> {
        let found = self.resolve(token, "").or_else(|| common(token));
        if found.is_none() {
            self.lost.push(token.to_owned());
        }
        found
    }

    /// Entrée de l'automatisation qui vaut `value` : elle se change au lancement.
    fn input(&mut self, name: &str, value: &str) -> String {
        if value.contains("{{") {
            return value.to_owned();
        }
        let same = |given: &Given| given.default.as_deref() == Some(value);
        let name = match self
            .inputs
            .iter()
            .find(|i| i.name.starts_with(name) && same(i))
        {
            Some(known) => known.name.clone(),
            None => {
                let name = unique(name, |n| self.inputs.iter().any(|i| i.name == n));
                self.inputs.push(Given {
                    name: name.clone(),
                    description: None,
                    default: Some(value.to_owned()),
                    secret: false,
                    extra: Map::new(),
                });
                name
            }
        };
        format!("{{{{inputs.{name}}}}}")
    }

    /// Valeur de `${token}` (`#TestCase#x`, `Étape#Response#//xpath`…) sous forme
    /// de texte à variables. `hint` : nom de l'extraction à créer.
    fn resolve(&mut self, token: &str, hint: &str) -> Option<String> {
        let (step, rest) = match token.strip_prefix('#') {
            Some(rest) => {
                let (scope, rest) = rest.split_once('#')?;
                (format!("#{scope}#"), rest)
            }
            None => {
                let (step, rest) = token.split_once('#')?;
                (step.to_owned(), rest)
            }
        };
        let rest = rest.trim_start_matches('#');
        let (property, path) = match rest.split_once('#') {
            Some((property, path)) => (property, Some(path)),
            None => (rest, None),
        };
        if let Some(&at) = self.by_name.get(&step)
            && matches!(property, "Response" | "ResponseAsXml")
        {
            let id = self.steps[at].id.clone();
            let Some(path) = path else {
                return Some(format!("{{{{steps.{id}.body}}}}"));
            };
            let (namespaces, path) = split_path(path).filter(|(_, path)| !path.contains("${"))?;
            // Comme SoapUI : le premier nœud trouvé.
            let path = if path.starts_with('/') {
                format!("({path})[1]")
            } else {
                path
            };
            let known =
                self.steps[at].extract.0.iter().find(|(_, e)| {
                    e.xpath.as_deref() == Some(&path) && e.namespaces.0 == namespaces
                });
            let name = match known {
                Some((name, _)) => name.clone(),
                None => {
                    let base = if hint.is_empty() {
                        path.trim_end_matches(")[1]")
                            .trim_end_matches("/text()")
                            .rsplit(['/', ':', '@'])
                            .next()
                            .unwrap_or_default()
                    } else {
                        hint
                    };
                    // Préfixé : `body`, `status`… sont réservés.
                    let name = unique(&format!("x-{}", slugify(base)), |n| {
                        self.steps[at].extract.0.iter().any(|(known, _)| known == n)
                    });
                    let extractor = Extractor {
                        from: ExtractFrom::Body,
                        path: None,
                        xpath: Some(path),
                        namespaces: Named(namespaces),
                        name: None,
                        pattern: None,
                        group: None,
                        code: None,
                        default: None,
                        secret: false,
                        save_to: None,
                        extra: Map::new(),
                    };
                    self.steps[at].extract.0.push((name.clone(), extractor));
                    name
                }
            };
            return Some(format!("{{{{steps.{id}.{name}}}}}"));
        }
        if path.is_some() {
            return None;
        }
        let key = (step, property.to_owned());
        if let Some(value) = self.bound.get(&key) {
            return Some(value.clone());
        }
        let value = self.scopes.get(&key.0)?.get(property)?.clone();
        let expanded = if value.contains("${") {
            self.expand(&value)
        } else {
            value
        };
        let value = self.input(&input_name(property), &expanded);
        self.bound.insert(key, value.clone());
        Some(value)
    }
}

/// Nom admis dans une expression.
fn input_name(name: &str) -> String {
    let clean: String = name
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if clean.is_empty() {
        "value".to_owned()
    } else {
        clean
    }
}

/// Remplace chaque `${…}` ; ceux que `known` ne connaît pas restent tels quels.
fn expand(text: &str, known: &mut dyn FnMut(&str) -> Option<String>) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find("${") {
        let Some(end) = rest[at..].find('}') else {
            break;
        };
        out.push_str(&rest[..at]);
        let token = &rest[at + 2..at + end];
        match known(token) {
            Some(value) => out.push_str(&value),
            None => out.push_str(&rest[at..=at + end]),
        }
        rest = &rest[at + end + 1..];
    }
    out + rest
}

/// Fonctions Groovy courantes qui ont un équivalent direct.
fn common(token: &str) -> Option<String> {
    let code = token.strip_prefix('=')?.trim();
    let name = match code {
        "java.util.UUID.randomUUID()"
        | "UUID.randomUUID()"
        | "java.util.UUID.randomUUID().toString()" => "$guid",
        _ => return None,
    };
    Some(format!("{{{{{name}}}}}"))
}

fn label(assertion: &Element) -> String {
    let named = name_of(assertion);
    if !named.is_empty() {
        return named;
    }
    match assertion.attr("type").unwrap_or_default() {
        NO_FAULT => "Not SOAP Fault",
        FAULT => "SOAP Fault",
        "Simple Contains" => "Contains",
        "Simple NotContains" => "Not Contains",
        kind => kind,
    }
    .to_owned()
}

/// `<con:entry key="…" value="…"/>`, sérialisés dans un réglage.
fn headers(setting: &str) -> Vec<KeyValue> {
    let Ok(root) = xml::parse(setting) else {
        return Vec::new();
    };
    let single = (root.name.local == "entry").then_some(&root);
    con(&root, "entry")
        .chain(single)
        .filter_map(|e| Some(kv(e.attr("key")?, e.attr("value").unwrap_or_default())))
        .collect()
}

fn empty_step(id: String) -> Step {
    let map = Map(vec![("id".to_owned(), Node::string(id))]);
    Step::from_node(Node::Map(map), "").expect("seul `id` est obligatoire")
}

/// Textes d'une assertion. Les scripts ne voient pas `steps.…` : chaque valeur
/// passe par une variable `with` de l'étape.
struct Replaced<'a> {
    flow: &'a mut Case,
    with: &'a mut Vec<(String, String)>,
}

impl Replaced<'_> {
    /// Expression JavaScript de `text`.
    fn text(&mut self, text: &str) -> String {
        let mut used = false;
        let out = expand(text, &mut |token| {
            let value = self.flow.known(token)?;
            used = true;
            let known = self.with.iter().find(|(_, v)| *v == value);
            let name = known.map(|(name, _)| name.clone()).unwrap_or_else(|| {
                let name = format!("expected{}", self.with.len() + 1);
                self.with.push((name.clone(), value));
                name
            });
            Some(format!("{{{{{name}}}}}"))
        });
        if used {
            format!("pm.variables.replaceIn({})", js(&out))
        } else {
            js(&out)
        }
    }
}

/// Corps du test d'une assertion ; `None` si elle n'a pas d'équivalent.
fn check(kind: &str, config: &Element, replaced: &mut Replaced<'_>) -> Option<String> {
    let flag = |name: &str| text(config, name).trim() == "true";
    Some(match kind {
        "Simple Contains" | "Simple NotContains" => {
            let token = text(config, "token").replace("\r\n", "\n");
            let not = if kind == "Simple Contains" {
                ""
            } else {
                "not."
            };
            let body = "pm.response.text().replace(/\\r\\n/g, \"\\n\")";
            if token.is_empty() {
                return Some(String::new());
            }
            if flag("useRegEx") {
                let (mut flags, mut pattern) = ("s".to_owned(), token.as_str());
                if let Some((given, rest)) = pattern
                    .strip_prefix("(?")
                    .and_then(|rest| rest.split_once(')'))
                    && !given.is_empty()
                    && given.chars().all(|c| "ims".contains(c))
                {
                    flags.push_str(given);
                    pattern = rest;
                }
                if flag("ignoreCase") {
                    flags.push('i');
                }
                let flags: String = ["i", "m", "s"]
                    .into_iter()
                    .filter(|f| flags.contains(f))
                    .collect();
                let pattern = replaced.text(pattern);
                format!(
                    "  pm.expect({body}).to.{not}match(new RegExp({pattern}, {}));\n",
                    js(&flags)
                )
            } else {
                let upper = if flag("ignoreCase") {
                    ".toUpperCase()"
                } else {
                    ""
                };
                let token = replaced.text(&token);
                format!("  pm.expect({body}{upper}).to.{not}include({token}{upper});\n")
            }
        }
        "XPath Match" => {
            let (namespaces, path) = split_path(&text(config, "path"))?;
            let given: serde_json::Map<String, Value> = namespaces
                .into_iter()
                .map(|(p, uri)| (p, json!(uri)))
                .collect();
            let content = text(config, "content");
            let found = format!(
                "  const found = [uf.xml.xpath({}, {})].flat().map(String);\n",
                replaced.text(&path),
                Value::Object(given)
            );
            let expected = replaced.text(&content);
            if flag("allowWildcards") {
                format!(
                    "{found}  const like = {expected}.split(\"*\").map((t) => t.replace(/[.+?^${{}}()|[\\]\\\\]/g, \"\\\\$&\"));\n  pm.expect(found.some((v) => new RegExp(`^${{like.join(\".*\")}}$`, \"s\").test(v)), String(found)).to.eql(true);\n"
                )
            } else if !path.ends_with("text()") && xml::parse(&content).is_ok() {
                // Un fragment attendu est comparé par ses textes.
                format!(
                    "{found}  const plain = (t) => t.replace(/\\s+/g, \"\");\n  pm.expect(found.map(plain)).to.include(plain(uf.xml.xpath(\"string(/*)\", {{}}, {expected})));\n"
                )
            } else {
                format!("{found}  pm.expect(found).to.include({expected});\n")
            }
        }
        "SOAP Response" => "  uf.soap.body();\n".to_owned(),
        NO_FAULT => "  pm.expect(uf.soap.fault()).to.eql(null);\n".to_owned(),
        FAULT => "  pm.expect(uf.soap.fault()).to.not.eql(null);\n".to_owned(),
        "Valid HTTP Status Codes" | "Invalid HTTP Status Codes" => {
            let not = if kind.starts_with("Valid") {
                ""
            } else {
                "not."
            };
            let codes = replaced.text(&text(config, "codes"));
            format!(
                "  pm.expect({codes}.split(\",\").map((c) => c.trim())).to.{not}include(String(pm.response.code));\n"
            )
        }
        _ => return None,
    })
}
