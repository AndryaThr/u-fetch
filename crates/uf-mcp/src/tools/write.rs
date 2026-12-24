//! Écriture dans la collection, avec la même validation que l'interface. Jamais de
//! commit : l'utilisateur relit d'abord.

use std::path::Path;

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use uf_core::convert::ir::Input;
use uf_core::{CoreError, EntryKind, automation, import, request, variables};
use uf_model::collection::{McpConfirm, McpMode};

use super::read::{ById, Definition};
use super::{Call, Def, def, value};

pub(super) fn tools() -> Vec<Def> {
    let write = McpMode::Write;
    let confirm = McpConfirm::Write;
    vec![
        def("create_request", write, "Create a request file. `definition` has the form returned by get_request. Use {{variables}} for hosts and secrets, never a secret in clear.", create_request).confirmed(confirm),
        def("update_request", write, "Change a request file. `changes` is merged into its definition: objects by key, lists replaced, `null` removes a field.", update_request).confirmed(confirm),
        def("delete_request", write, "Delete a request file.", delete_request).confirmed(McpConfirm::Delete),
        def("create_automation", write, "Create an automation. `definition` has the form returned by get_automation. Check it with run_automation and `dryRun`.", create_automation).confirmed(confirm),
        def("update_automation", write, "Change an automation: each field given replaces the current one.", update_automation).confirmed(confirm),
        def("set_variable", write, "Set the current value of a variable, on this computer only. Secret variables are refused.", set_variable).confirmed(confirm),
        def("import", write, "Import a Postman, Insomnia, OpenAPI, HAR, cURL, Bruno, .http, WSDL… document into a new folder. Returns what was approximated or ignored.", import_document).confirmed(confirm),
        def("export", write, "Export the collection or a folder to `exports/`, in another format (postman, openapi, bruno, http-file, curl…).", export).confirmed(confirm),
    ]
}

/// Identité d'un fichier : l'agent ne la choisit pas.
const IDENTITY: [&str; 2] = ["format", "id"];

fn refuse_identity(fields: &Map<String, Value>) -> Result<(), CoreError> {
    match IDENTITY.iter().find(|key| fields.contains_key(**key)) {
        Some(field) => Err(CoreError::new("mcp-override-field").arg("field", *field)),
        None => Ok(()),
    }
}

fn definition(call: &Call, path: String) -> Result<Definition, CoreError> {
    let item = call.ws.tree.read_request(&path)?;
    Ok(Definition::new(
        uf_core::runner::identity(&item).0,
        path,
        request::item_to_json(&item),
    ))
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CreateRequest {
    /// Parent folder path, such as `collection/users`; default: the root
    folder: Option<String>,
    /// `request` (HTTP, default), `graphql`, `soap`, `grpc`, `ws`, `sse`, `sio`, `mqtt`, `llm` or `mcp`
    protocol: Option<String>,
    name: String,
    /// Such as `{ "method": "POST", "url": "{{baseUrl}}/users", "headers": [{ "name": "…", "value": "…" }], "body": { "type": "json", "content": "{…}" } }`
    definition: Map<String, Value>,
}

/// Dossier parent, tel que l'arbre l'attend.
pub(super) fn parent(call: &Call, folder: Option<String>) -> Result<Option<String>, CoreError> {
    let Some(folder) = folder else {
        return Ok(None);
    };
    let folder = folder.replace('\\', "/");
    let folder = folder
        .trim_end_matches("_folder.yaml")
        .trim_end_matches('/');
    if folder.is_empty() || folder == "collection" {
        return Ok(None);
    }
    let path = format!("{folder}/_folder.yaml");
    call.entry(&path, |kind| kind == EntryKind::Folder)
        .map(|entry| Some(entry.path))
}

fn create_request(call: &Call, input: CreateRequest) -> Result<Definition, CoreError> {
    refuse_identity(&input.definition)?;
    let wanted = input.protocol.as_deref().unwrap_or("request");
    let kind = serde_json::from_value::<EntryKind>(json!(wanted))
        .ok()
        .filter(|kind| kind.is_request())
        .ok_or_else(|| {
            CoreError::new("mcp-arguments").arg("message", format!("protocol: {wanted}"))
        })?;
    let parent = parent(call, input.folder)?;
    let tree = &call.ws.tree;
    let path = tree.create(kind, parent.as_deref(), &input.name)?;
    let filled = tree.read_request(&path).and_then(|item| {
        let item = request::patched(&path, &item, &Value::Object(input.definition))?;
        tree.save_item(&path, item)
    });
    if let Err(error) = filled {
        // Pas de fichier vide pour une définition refusée.
        tree.delete(&path)?;
        return Err(error);
    }
    definition(call, path)
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct UpdateRequest {
    /// Request id or path
    id: String,
    changes: Map<String, Value>,
}

fn update_request(call: &Call, input: UpdateRequest) -> Result<Definition, CoreError> {
    refuse_identity(&input.changes)?;
    let path = call.request(&input.id)?.path;
    let tree = &call.ws.tree;
    let item = request::patched(
        &path,
        &tree.read_request(&path)?,
        &Value::Object(input.changes),
    )?;
    tree.save_item(&path, item)?;
    definition(call, path)
}

#[derive(Serialize, JsonSchema)]
struct Done {
    path: String,
}

fn delete_request(call: &Call, input: ById) -> Result<Done, CoreError> {
    let path = call.request(&input.id)?.path;
    call.ws.tree.delete(&path)?;
    Ok(Done { path })
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CreateAutomation {
    name: String,
    /// `{ "inputs": […], "steps": [{ "id": "…", "request": "<request id>", "extract": {…}, "expect": {…} }], "outputs": […] }`
    definition: Map<String, Value>,
}

/// Remplace les champs donnés d'une automatisation et l'enregistre si elle est valide.
fn save_automation(
    call: &Call,
    path: &str,
    fields: Map<String, Value>,
) -> Result<Definition, CoreError> {
    let tree = &call.ws.tree;
    let current = tree.read_automation(path)?;
    let mut draft = automation::to_draft(&current);
    if let Some(map) = draft.as_object_mut() {
        for (key, field) in fields {
            if field.is_null() {
                map.remove(&key);
            } else {
                map.insert(key, field);
            }
        }
    }
    let changed = automation::from_draft(&draft)?;
    automation::check(&changed)?;
    let shown = automation::to_draft(&changed);
    tree.save_item(path, uf_core::Item::Automation(changed))?;
    Ok(Definition::new(current.id, path.to_owned(), shown))
}

fn create_automation(call: &Call, input: CreateAutomation) -> Result<Definition, CoreError> {
    refuse_identity(&input.definition)?;
    let tree = &call.ws.tree;
    let path = tree.create(EntryKind::Automation, None, &input.name)?;
    let saved = save_automation(call, &path, input.definition);
    if saved.is_err() {
        tree.delete(&path)?;
    }
    saved
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct UpdateAutomation {
    /// Automation id or path
    id: String,
    changes: Map<String, Value>,
}

fn update_automation(call: &Call, input: UpdateAutomation) -> Result<Definition, CoreError> {
    refuse_identity(&input.changes)?;
    let path = call.automation(&input.id)?.path;
    save_automation(call, &path, input.changes)
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SetVariable {
    name: String,
    /// Absent: go back to the value of the file
    value: Option<String>,
    /// Environment name or id; absent: the collection variables
    environment: Option<String>,
}

#[derive(Serialize, JsonSchema)]
struct Set {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    environment: Option<String>,
}

fn set_variable(call: &Call, input: SetVariable) -> Result<Set, CoreError> {
    let access = input
        .environment
        .as_deref()
        .map(|name| call.access(Some(name)))
        .transpose()?;
    let environment = access.as_ref().and_then(|access| access.id.as_deref());
    let loaded = call
        .ws
        .variables(crate::workspace::ROOT_FILE, environment)?;
    let known = loaded
        .resolver
        .scopes()
        .iter()
        .filter_map(|scope| scope.get(&input.name));
    let secret = known.into_iter().any(|value| value.secret)
        || loaded
            .missing_secrets
            .iter()
            .any(|missing| missing.name == input.name);
    if secret {
        return Err(CoreError::new("mcp-variable-secret").arg("name", input.name));
    }
    let scope = if environment.is_some() {
        "environment"
    } else {
        "collection"
    };
    let storage = call.ws.tree.storage();
    variables::set_current(
        storage,
        scope,
        environment,
        &input.name,
        input.value.as_deref(),
    )?;
    Ok(Set {
        name: input.name,
        environment: access.and_then(|access| access.name),
    })
}

#[derive(Deserialize, JsonSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
struct Import {
    /// Content of the document
    text: String,
    /// File name, which helps to recognize the format, such as `petstore.yaml`
    file_name: String,
    /// Parent folder path; default: the root
    folder: Option<String>,
}

#[derive(Serialize, JsonSchema)]
struct Imported {
    /// Folder created; absent when the document only brings files or environments
    #[serde(skip_serializing_if = "Option::is_none")]
    folder: Option<String>,
    report: Value,
}

fn import_document(call: &Call, input: Import) -> Result<Imported, CoreError> {
    let parent = parent(call, input.folder)?;
    let import = import::preview_one(&Input::new(input.file_name, input.text))?;
    call.shared
        .learn(import.secrets.iter().map(|secret| secret.value.clone()));
    let folder = import::apply_into(&call.ws.tree, &import, parent.as_deref())?;
    import::store_secrets(call.ws.secrets.as_ref(), &call.ws.id, &import)?;
    Ok(Imported {
        folder,
        report: value(import::summary(&import)),
    })
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct Export {
    format: String,
    /// Folder path; default: the whole collection
    folder: Option<String>,
}

#[derive(Serialize, JsonSchema)]
struct Exported {
    /// Files written, relative to the collection
    files: Vec<String>,
    report: Value,
}

fn export(call: &Call, input: Export) -> Result<Exported, CoreError> {
    let folder = parent(call, input.folder)?;
    let export = import::export(
        &call.ws.tree,
        folder.as_deref(),
        import::export_format(&input.format)?,
    )?;
    let root = call.ws.tree.root();
    let name = export
        .files
        .first()
        .map(|(name, _)| name.clone())
        .unwrap_or_default();
    let dir = root.join("exports");
    let main = dir.join(Path::new(&name).file_name().unwrap_or_default());
    let io = |error: std::io::Error| {
        CoreError::new("io")
            .arg("path", "exports")
            .arg("message", error.to_string())
    };
    std::fs::create_dir_all(&dir).map_err(io)?;
    if main.exists() {
        return Err(CoreError::new("export-file-exists").arg("path", main.display().to_string()));
    }
    let written = import::write_export(&export, &main)?;
    let relative = |path: &Path| {
        path.strip_prefix(root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/")
    };
    Ok(Exported {
        files: written.iter().map(|path| relative(path)).collect(),
        report: value(json!({
            "approximations": import::notes(&export.report.approximations),
            "ignored": import::notes(&export.report.ignored),
        })),
    })
}
