//! Représentation commune d'un import (plan 22) : un arbre de records `uf-model`
//! prêts à écrire, plus un rapport. Aucun accès disque ni réseau.

use std::collections::BTreeMap;

use serde_json::Value;
use uf_model::automation::Automation;
use uf_model::collection::{
    Body, BodyType, Environment, Example, Folder, GraphqlRequest, KeyValue, Request, SoapRequest,
};
use uf_model::node::{Map, Node, Scalar};
use uf_model::{CoreError, order};

/// Fichier ou contenu à importer. `files` : fichiers voisins (dossier Bruno,
/// `$ref` externes d'OpenAPI), par chemin relatif.
#[derive(Debug, Clone, Default)]
pub struct Input {
    pub name: String,
    pub bytes: Vec<u8>,
    /// Adresse ou chemin d'où vient l'entrée, base des imports relatifs d'un WSDL.
    pub location: String,
    pub files: BTreeMap<String, Vec<u8>>,
}

impl Input {
    pub fn new(name: impl Into<String>, bytes: impl Into<Vec<u8>>) -> Self {
        Self {
            name: name.into(),
            bytes: bytes.into(),
            location: String::new(),
            files: BTreeMap::new(),
        }
    }

    pub fn text(&self) -> String {
        let bytes = self
            .bytes
            .strip_prefix(b"\xEF\xBB\xBF")
            .unwrap_or(&self.bytes);
        String::from_utf8_lossy(bytes).into_owned()
    }
}

/// Remarque du rapport : `code` est traduit par la clé Fluent `convert-<code>`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Note {
    /// Chemin JSON, `fichier:ligne` ou nom de l'élément.
    pub location: String,
    pub code: String,
    pub args: BTreeMap<String, String>,
}

impl Note {
    pub fn new(location: impl Into<String>, code: &str) -> Self {
        Self {
            location: location.into(),
            code: code.to_owned(),
            args: BTreeMap::new(),
        }
    }

    pub fn arg(mut self, name: &str, value: impl Into<String>) -> Self {
        self.args.insert(name.to_owned(), value.into());
        self
    }
}

/// Rapport d'import ou d'export. `--strict` (CLI) : échec si `ignored` n'est pas vide.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    pub imported: u32,
    pub approximations: Vec<Note>,
    pub ignored: Vec<Note>,
}

/// Élément importé, dans l'ordre d'origine.
#[derive(Debug, Clone, PartialEq)]
pub enum ImportItem {
    Folder {
        folder: Folder,
        children: Vec<ImportItem>,
    },
    Request {
        request: Request,
        examples: Vec<Example>,
    },
    Graphql(GraphqlRequest),
    Soap(SoapRequest),
    /// Protocoles autres que HTTP.
    Live(Box<crate::live::Live>),
}

impl ImportItem {
    pub fn name(&self) -> &str {
        match self {
            ImportItem::Folder { folder, .. } => folder.name.as_deref().unwrap_or_default(),
            ImportItem::Request { request, .. } => &request.name,
            ImportItem::Graphql(request) => &request.name,
            ImportItem::Soap(request) => &request.name,
            ImportItem::Live(request) => request.name(),
        }
    }

    /// Nombre de requêtes (tous niveaux).
    pub fn requests(&self) -> usize {
        match self {
            ImportItem::Folder { children, .. } => children.iter().map(Self::requests).sum(),
            _ => 1,
        }
    }
}

/// Résultat d'un import : réglages de la racine (`collection/_folder.yaml` :
/// variables, auth, headers, docs), éléments, environnements et fichiers libres
/// (schémas `specs/…`).
#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    pub format: Format,
    pub name: String,
    pub root: Folder,
    pub items: Vec<ImportItem>,
    pub environments: Vec<Environment>,
    pub files: Vec<(String, Vec<u8>)>,
    /// Automatisations (suites de tests d'un projet SoapUI).
    pub automations: Vec<Automation>,
    /// Adresses citées et non lues : rien n'est téléchargé sans demande.
    pub missing: Vec<String>,
    /// Spécification de `files` à laquelle la collection reste liée (plan 53).
    pub spec: Option<String>,
    /// Valeurs secrètes, à ranger au trousseau (jamais dans un fichier).
    pub secrets: Vec<Secret>,
    pub report: Report,
}

/// Valeur d'une variable secrète d'environnement (`scope` : id de l'environnement).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Secret {
    pub scope: String,
    pub name: String,
    pub value: String,
}

impl Import {
    /// Import vide nommé `name`, racine d'identifiant `root_id`.
    pub fn new(format: Format, name: impl Into<String>, root_id: String) -> Self {
        Self {
            format,
            name: name.into(),
            root: folder(root_id, None),
            items: Vec::new(),
            environments: Vec::new(),
            files: Vec::new(),
            automations: Vec::new(),
            missing: Vec::new(),
            spec: None,
            secrets: Vec::new(),
            report: Report::default(),
        }
    }

    /// Range l'environnement : les variables secrètes (déclarées, ou au nom
    /// évocateur) perdent leur valeur au profit de [`Import::secrets`].
    pub fn push_environment(&mut self, mut environment: Environment, location: &str) {
        for variable in &mut environment.variables {
            if !(variable.secret || looks_secret(&variable.name)) {
                continue;
            }
            if !variable.secret {
                self.report.approximations.push(
                    Note::new(location, "secret-suggested").arg("name", variable.name.clone()),
                );
            }
            variable.secret = true;
            if let Some(value) = variable.value.take().filter(|v| !v.is_empty()) {
                self.secrets.push(Secret {
                    scope: environment.id.clone(),
                    name: variable.name.clone(),
                    value,
                });
            }
        }
        self.environments.push(environment);
    }

    pub fn requests(&self) -> usize {
        self.items.iter().map(ImportItem::requests).sum()
    }
}

/// Formats reconnus.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Postman,
    PostmanEnvironment,
    /// Export de compte : plusieurs collections, voir `import_all`.
    PostmanDump,
    Insomnia,
    InsomniaV5,
    Opencollection,
    Hoppscotch,
    Thunder,
    Httpie,
    HttpFile,
    Openapi,
    Har,
    Curl,
    GraphqlSchema,
    Asyncapi,
    /// AsyncAPI 2.6, à l'export ; l'import lit les deux versions.
    Asyncapi2,
    Yaak,
    Altair,
    Wsdl,
    Soapui,
    Proto,
    /// Paw / RapidAPI for Mac, export JSON (plan 35, lot P5).
    Paw,
    /// RAML 1.0 (plan 35, lot P5).
    Raml,
    /// Lu par un plugin (plan 64), jamais détecté ici.
    Plugin,
}

impl Format {
    pub fn code(self) -> &'static str {
        match self {
            Format::Postman => "postman",
            Format::PostmanEnvironment => "postman-environment",
            Format::PostmanDump => "postman-dump",
            Format::Insomnia => "insomnia",
            Format::InsomniaV5 => "insomnia-v5",
            Format::Opencollection => "opencollection",
            Format::Hoppscotch => "hoppscotch",
            Format::Thunder => "thunder-client",
            Format::Httpie => "httpie",
            Format::HttpFile => "http-file",
            Format::Openapi => "openapi",
            Format::Har => "har",
            Format::Curl => "curl",
            Format::GraphqlSchema => "graphql-schema",
            Format::Asyncapi => "asyncapi",
            Format::Asyncapi2 => "asyncapi-2",
            Format::Yaak => "yaak",
            Format::Altair => "altair",
            Format::Wsdl => "wsdl",
            Format::Soapui => "soapui",
            Format::Proto => "proto",
            Format::Paw => "paw",
            Format::Raml => "raml",
            Format::Plugin => "plugin",
        }
    }
}

/// Fabrique d'identifiants (ULID fournis par l'appelant : la crate reste portable).
pub type Ids<'a> = &'a mut dyn FnMut() -> String;

pub fn invalid(format: &str, message: impl Into<String>) -> CoreError {
    CoreError::new("import-invalid")
        .arg("format", format.to_owned())
        .arg("message", message.into())
}

/// Entrée qui n'est pas au format attendu.
pub fn unknown_format(input: &Input) -> CoreError {
    CoreError::new("import-unknown-format").arg("name", input.name.clone())
}

/// Clés d'ordre successives (indexation fractionnaire), dans l'ordre d'origine.
#[derive(Debug, Default)]
pub struct Orders {
    last: Option<String>,
}

impl Orders {
    pub fn next_key(&mut self) -> Option<String> {
        let key = order::between(self.last.as_deref(), None).ok()?;
        self.last = Some(key.clone());
        Some(key)
    }
}

pub fn kv(name: impl Into<String>, value: impl Into<String>) -> KeyValue {
    KeyValue {
        name: name.into(),
        value: Some(value.into()),
        enabled: true,
        description: None,
        extra: Map::new(),
    }
}

pub fn folder(id: String, name: Option<String>) -> Folder {
    Folder {
        format: uf_model::collection::FORMAT,
        id,
        name,
        order: None,
        headers: Vec::new(),
        variables: Vec::new(),
        auth: None,
        scripts: None,
        settings: None,
        docs: None,
        spec: None,
        extra: Map::new(),
    }
}

pub fn request(
    id: String,
    name: impl Into<String>,
    method: &str,
    url: impl Into<String>,
) -> Request {
    Request {
        format: uf_model::collection::FORMAT,
        id,
        name: name.into(),
        order: None,
        method: method.to_owned(),
        url: url.into(),
        path_params: Vec::new(),
        params: Vec::new(),
        headers: Vec::new(),
        body: None,
        auth: None,
        scripts: None,
        settings: None,
        expect: None,
        docs: None,
        extra: Map::new(),
    }
}

pub fn text_body(kind: BodyType, content: impl Into<String>) -> Body {
    Body {
        kind,
        content: Some(content.into()),
        src: None,
        fields: Vec::new(),
        extra: Map::new(),
    }
}

/// Type de body texte d'après un Content-Type (ou un langage déclaré).
pub fn body_type_for(content_type: &str) -> BodyType {
    let lower = content_type.to_ascii_lowercase();
    if lower.contains("json") {
        BodyType::Json
    } else if lower.contains("xml") {
        BodyType::Xml
    } else if lower.contains("html") {
        BodyType::Html
    } else if lower.contains("javascript") {
        BodyType::Javascript
    } else {
        BodyType::Text
    }
}

/// JSON → nœud, sans perte : `null` devient le scalaire nu `null` (relu en `null`).
pub fn json_to_node(value: &Value) -> Node {
    match value {
        Value::Null => Node::plain("null"),
        Value::Bool(b) => Node::plain(b.to_string()),
        Value::Number(n) => Node::plain(n.to_string()),
        Value::String(s) => Node::string(s.clone()),
        Value::Array(items) => Node::Seq(items.iter().map(json_to_node).collect()),
        // Clés triées : l'ordre d'un objet JSON n'a pas de sens, et il varie
        // selon que `serde_json` garde ou non l'ordre d'insertion.
        Value::Object(map) => {
            let mut entries: Vec<(String, Node)> = map
                .iter()
                .map(|(k, v)| (k.clone(), json_to_node(v)))
                .collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            Node::Map(Map(entries))
        }
    }
}

/// Nœud → JSON, réciproque de [`json_to_node`].
pub fn node_to_json(node: &Node) -> Value {
    match node {
        Node::Scalar(Scalar { text, plain: true }) => match text.as_str() {
            "null" | "~" => Value::Null,
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            text => text
                .parse::<i64>()
                .map(Value::from)
                .ok()
                .or_else(|| {
                    text.parse::<f64>()
                        .ok()
                        .and_then(serde_json::Number::from_f64)
                        .map(Value::Number)
                })
                .unwrap_or_else(|| Value::String(text.to_owned())),
        },
        Node::Scalar(scalar) => Value::String(scalar.text.clone()),
        Node::Seq(items) => Value::Array(items.iter().map(node_to_json).collect()),
        Node::Map(map) => Value::Object(
            map.0
                .iter()
                .map(|(k, v)| (k.clone(), node_to_json(v)))
                .collect(),
        ),
    }
}

/// Range `data` sous `ext.<format>` des clés inconnues `extra` (retour sans perte).
pub fn put_ext(extra: &mut Map, format: &str, data: Value) {
    if data.as_object().is_some_and(serde_json::Map::is_empty) || data.is_null() {
        return;
    }
    let mut ext = match extra.take("ext") {
        Some(Node::Map(map)) => map,
        _ => Map::new(),
    };
    ext.push(format, json_to_node(&data));
    extra.push("ext", Node::Map(ext));
}

/// Données `ext.<format>` conservées à l'import.
pub fn get_ext(extra: &Map, format: &str) -> Option<Value> {
    match extra.get("ext") {
        Some(Node::Map(ext)) => ext.get(format).map(node_to_json),
        _ => None,
    }
}

/// Nom de variable qui évoque un secret (proposé au trousseau, plan 15).
pub fn looks_secret(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [
        "token", "password", "passwd", "secret", "apikey", "api_key", "api-key", "key",
    ]
    .iter()
    .any(|word| lower.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_and_nodes_round_trip() {
        let value = serde_json::json!({"a": null, "b": [1, 2.5, "x", true], "c": {"d": "007"}});
        assert_eq!(node_to_json(&json_to_node(&value)), value);
        let mut extra = Map::new();
        put_ext(&mut extra, "postman", serde_json::json!({"id": "x"}));
        put_ext(&mut extra, "insomnia", serde_json::json!({"_id": "y"}));
        assert_eq!(get_ext(&extra, "postman").unwrap()["id"], "x");
        assert_eq!(get_ext(&extra, "insomnia").unwrap()["_id"], "y");
    }

    #[test]
    fn orders_follow_the_original_order() {
        let mut orders = Orders::default();
        let keys: Vec<String> = (0..50).map(|_| orders.next_key().unwrap()).collect();
        let mut sorted = keys.clone();
        sorted.sort();
        assert_eq!(keys, sorted);
    }
}
