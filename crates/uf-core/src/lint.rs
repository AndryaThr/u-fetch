//! Diagnostics de collection (plan 14) : variables non définies, cycles, URL en
//! dur, secrets en clair. Textes traduits dans `locales/*/lint.ftl`.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use serde::Serialize;
use uf_db::GlobalVariable;
use uf_model::collection::{Folder, Variable};
use uf_model::node::Node;
use uf_model::record::ToNode;
use uf_model::settings::RequestDefaults;
use uf_model::{CoreError, ErrorArg};
use uf_store::file::Item;
use uf_store::storage::Storage;

use crate::request::{self, EffectiveRequest};
use crate::secrets::SecretStore;
use crate::settings::SettingsStore;
use crate::variables::{self, LoadedVariables};

/// Position d'un diagnostic dans le texte d'un champ (octets).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct TextSpan {
    #[cfg_attr(feature = "specta", specta(type = f64))]
    pub start: usize,
    #[cfg_attr(feature = "specta", specta(type = f64))]
    pub end: usize,
}

/// Un problème signale dans un fichier de la collection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct Diagnostic {
    pub item_id: String,
    pub path: String,
    pub span: TextSpan,
    pub code: String,
    /// Arguments du message Fluent `lint-<code>`. `field` nomme le champ visé.
    pub args: BTreeMap<String, String>,
}

impl Diagnostic {
    /// Remarque sur un champ entier, sans position dans son texte.
    pub(crate) fn whole(id: &str, path: &str, code: &str, args: Vec<(&str, String)>) -> Self {
        Self {
            item_id: id.to_owned(),
            path: path.to_owned(),
            span: TextSpan { start: 0, end: 0 },
            code: code.to_owned(),
            args: args
                .into_iter()
                .map(|(key, value)| (key.to_owned(), value))
                .collect(),
        }
    }
}

struct Emitter {
    out: Vec<Diagnostic>,
    seen: HashSet<String>,
}

impl Emitter {
    fn new() -> Self {
        Self {
            out: Vec::new(),
            seen: HashSet::new(),
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push(
        &mut self,
        item_id: &str,
        path: &str,
        code: &str,
        start: usize,
        end: usize,
        args: Vec<(&str, String)>,
    ) {
        let key = format!("{item_id}|{path}|{code}|{start}|{end}|{args:?}");
        if !self.seen.insert(key) {
            return;
        }
        self.out.push(Diagnostic {
            span: TextSpan { start, end },
            ..Diagnostic::whole(item_id, path, code, args)
        });
    }
}

fn item_id(item: &Item) -> String {
    match item {
        Item::Folder(f) => f.id.clone(),
        Item::Environment(e) => e.id.clone(),
        Item::Manifest(m) => m.id.clone(),
        Item::Example(e) => e.id.clone(),
        Item::Snapshot(s) => s.id.clone(),
        Item::Automation(a) => a.id.clone(),
        request => request
            .head()
            .map(|head| head.id.to_owned())
            .unwrap_or_default(),
    }
}

fn arg_text(error: &CoreError, key: &str) -> Option<String> {
    match error.args.get(key)? {
        ErrorArg::Text(text) => Some(text.clone()),
        ErrorArg::Number(number) => Some(number.to_string()),
    }
}

fn push_setting_templates(out: &mut Vec<(String, String)>, settings: &RequestDefaults) {
    for (name, value) in [
        ("settings.userAgent", &settings.user_agent),
        ("settings.tlsCiphers", &settings.tls_ciphers),
        ("settings.proxy", &settings.proxy),
    ] {
        if let Some(text) = value {
            out.push((name.to_owned(), text.clone()));
        }
    }
    for (index, entry) in settings.dns_overrides.iter().enumerate() {
        out.push((
            format!("settings.dnsOverrides[{index}].host"),
            entry.host.clone(),
        ));
        out.push((
            format!("settings.dnsOverrides[{index}].address"),
            entry.address.clone(),
        ));
    }
}

/// Champs texte d'une requête effective qui passent par les variables.
fn effective_templates(request: &EffectiveRequest) -> Vec<(String, String)> {
    let mut out = vec![("url".to_owned(), request.url.clone())];
    for (index, header) in request.headers.iter().enumerate() {
        if !header.enabled {
            continue;
        }
        out.push((format!("headers[{index}].name"), header.name.clone()));
        if let Some(value) = &header.value {
            out.push((format!("headers[{index}].value"), value.clone()));
        }
    }
    for (kind, list) in [
        ("params", &request.params),
        ("pathParams", &request.path_params),
    ] {
        for (index, param) in list.iter().enumerate() {
            if !param.enabled {
                continue;
            }
            out.push((format!("{kind}[{index}].name"), param.name.clone()));
            if let Some(value) = &param.value {
                out.push((format!("{kind}[{index}].value"), value.clone()));
            }
        }
    }
    if let Some(body) = &request.body {
        if let Some(content) = &body.content {
            out.push(("body.content".to_owned(), content.clone()));
        }
        if let Some(src) = &body.src {
            out.push(("body.src".to_owned(), src.clone()));
        }
        for (index, field) in body.fields.iter().enumerate() {
            if !field.enabled {
                continue;
            }
            out.push((format!("body.fields[{index}].name"), field.name.clone()));
            if let Some(value) = &field.value {
                out.push((format!("body.fields[{index}].value"), value.clone()));
            }
            if let Some(src) = &field.src {
                out.push((format!("body.fields[{index}].src"), src.clone()));
            }
            if let Some(content_type) = &field.content_type {
                out.push((
                    format!("body.fields[{index}].contentType"),
                    content_type.clone(),
                ));
            }
        }
    }
    push_setting_templates(&mut out, &request.settings);
    out
}

fn folder_templates(folder: &Folder) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for (index, header) in folder.headers.iter().enumerate() {
        if !header.enabled {
            continue;
        }
        out.push((format!("headers[{index}].name"), header.name.clone()));
        if let Some(value) = &header.value {
            out.push((format!("headers[{index}].value"), value.clone()));
        }
    }
    for (index, variable) in folder.variables.iter().enumerate() {
        if let Some(value) = &variable.value {
            out.push((format!("variables[{index}].value"), value.clone()));
        }
    }
    if let Some(settings) = &folder.settings {
        push_setting_templates(&mut out, settings);
    }
    out
}

fn variable_templates(variables: &[Variable]) -> Vec<(String, String)> {
    variables
        .iter()
        .enumerate()
        .filter_map(|(index, variable)| {
            variable
                .value
                .as_ref()
                .map(|value| (format!("variables[{index}].value"), value.clone()))
        })
        .collect()
}

fn check_templates(
    emitter: &mut Emitter,
    loaded: &LoadedVariables,
    item_id: &str,
    path: &str,
    templates: &[(String, String)],
) {
    for (field, template) in templates {
        match loaded.resolver.render(template) {
            Ok(rendered) => {
                for reference in &rendered.refs {
                    if reference.resolved.is_none() {
                        emitter.push(
                            item_id,
                            path,
                            "var-undefined",
                            reference.span.start,
                            reference.span.end,
                            vec![("name", reference.name.clone()), ("field", field.clone())],
                        );
                    }
                }
            }
            Err(error) => {
                let code = if error.code == "vars-cycle" {
                    "vars-cycle"
                } else {
                    continue;
                };
                let name = arg_text(&error, "name").unwrap_or_default();
                emitter.push(
                    item_id,
                    path,
                    code,
                    0,
                    template.len(),
                    vec![("name", name), ("field", field.clone())],
                );
            }
        }
    }
    // URL en dur alors qu'une variable a exactement cette valeur.
    if let Some((_, url)) = templates.iter().find(|(field, _)| field == "url") {
        for scope in loaded.resolver.scopes() {
            for (name, value) in &scope.vars {
                if value.secret || value.text.len() < 4 || !url.contains(&value.text) {
                    continue;
                }
                emitter.push(
                    item_id,
                    path,
                    "url-hardcoded",
                    0,
                    url.len(),
                    vec![("name", name.clone()), ("value", value.text.clone())],
                );
            }
        }
    }
}

/// Textes de l'auth qui passent par les variables.
fn auth_templates(node: &Node, out: &mut Vec<(String, String)>) {
    match node {
        Node::Scalar(scalar) if scalar.text.contains("{{") => {
            out.push(("auth".to_owned(), scalar.text.clone()));
        }
        Node::Scalar(_) => {}
        Node::Seq(items) => items.iter().for_each(|item| auth_templates(item, out)),
        Node::Map(map) => map.0.iter().for_each(|(_, item)| auth_templates(item, out)),
    }
}

/// Diagnostics d'un seul brouillon, avec ce dont il hérite : variables, et secrets de
/// la collection recopiés en clair.
pub(crate) fn draft(
    effective: &EffectiveRequest,
    item: &Item,
    path: &str,
    loaded: &LoadedVariables,
) -> Result<Vec<Diagnostic>, CoreError> {
    let id = item_id(item);
    let mut emitter = Emitter::new();
    let mut templates = effective_templates(effective);
    if let Some(auth) = &effective.auth {
        auth_templates(&auth.to_node(), &mut templates);
    }
    check_templates(&mut emitter, loaded, &id, path, &templates);
    for (field, text) in &templates {
        for (value, name) in variables::secret_entries(loaded) {
            if let Some(start) = text.find(value.as_str()) {
                let args = vec![("name", name), ("field", field.clone())];
                emitter.push(&id, path, "secret-clear", start, start + value.len(), args);
            }
        }
    }
    Ok(emitter.out)
}

/// Tous les diagnostics d'une collection (les environnements et dossiers sont
/// aussi vérifiés). `root` sert à résoudre les réglages par couche.
pub fn collection(
    storage: &dyn Storage,
    root: &Path,
    collection_id: &str,
    globals: &[GlobalVariable],
    secrets: &dyn SecretStore,
    settings: &SettingsStore,
) -> Result<Vec<Diagnostic>, CoreError> {
    let loaded_collection = uf_store::collection::load(storage)?;
    let mut emitter = Emitter::new();
    let mut ids: HashMap<String, String> = HashMap::new();
    for entry in &loaded_collection.entries {
        ids.insert(entry.path.clone(), item_id(&entry.file.item));
    }
    let mut secret_map: HashMap<String, String> = HashMap::new();

    for entry in &loaded_collection.entries {
        // Authentification `inherit` sans aucun parent qui en définisse une.
        let own_auth = match &entry.file.item {
            Item::Request(request) => request.auth.as_ref(),
            Item::Folder(folder) => folder.auth.as_ref(),
            _ => None,
        };
        if own_auth.is_some_and(|auth| auth.is_inherit()) {
            let chain = request::folder_chain(storage, &entry.path)?;
            let is_folder = matches!(entry.file.item, Item::Folder(_));
            let mut defined = false;
            for (index, (_, folder)) in chain.iter().enumerate() {
                // Pour un dossier, sa propre auth n'est pas un parent.
                if is_folder && index + 1 == chain.len() {
                    break;
                }
                if folder.auth.as_ref().is_some_and(|auth| !auth.is_inherit()) {
                    defined = true;
                    break;
                }
            }
            if !defined {
                emitter.push(
                    &item_id(&entry.file.item),
                    &entry.path,
                    "auth-inherit-missing",
                    0,
                    0,
                    vec![("field", "auth".to_owned())],
                );
            }
        }
        let templates: Vec<(String, String)> = match &entry.file.item {
            Item::Request(_) | Item::Soap(_) | Item::Llm(_) => {
                let request =
                    request::effective(storage, root, &entry.path, &entry.file.item, settings)?;
                effective_templates(&request)
            }
            Item::Folder(folder) => folder_templates(folder),
            Item::Environment(environment) => variable_templates(&environment.variables),
            _ => Vec::new(),
        };
        if templates.is_empty() {
            continue;
        }
        let loaded = variables::load_variables(
            storage,
            &entry.path,
            globals,
            secrets,
            collection_id,
            Vec::new(),
        )?;
        for (name, value) in variables::secret_entries(&loaded) {
            secret_map.insert(value, name);
        }
        check_templates(
            &mut emitter,
            &loaded,
            &item_id(&entry.file.item),
            &entry.path,
            &templates,
        );
    }

    // Secrets en clair dans n'importe quel fichier de la collection.
    if !secret_map.is_empty() {
        let mut values: Vec<(&String, &String)> = secret_map.iter().collect();
        values.sort_by_key(|(value, _)| std::cmp::Reverse(value.len()));
        for path in storage.list("").unwrap_or_default() {
            let Ok(bytes) = storage.read(&path) else {
                continue;
            };
            let Ok(text) = String::from_utf8(bytes) else {
                continue;
            };
            for (value, name) in &values {
                if let Some(start) = text.find(value.as_str()) {
                    emitter.push(
                        ids.get(&path).map(String::as_str).unwrap_or(""),
                        &path,
                        "secret-clear",
                        start,
                        start + value.len(),
                        vec![("name", name.to_string())],
                    );
                }
            }
        }
    }

    emitter.out.sort_by(|a, b| {
        a.path
            .cmp(&b.path)
            .then(a.span.start.cmp(&b.span.start))
            .then(a.code.cmp(&b.code))
            .then(a.args.cmp(&b.args))
    });
    Ok(emitter.out)
}
