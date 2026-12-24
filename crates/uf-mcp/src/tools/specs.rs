//! Spécification OpenAPI liée à la collection : relecture et synchronisation.

use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use uf_core::{CoreError, specs};
use uf_model::collection::{McpConfirm, McpMode};

use super::write::parent;
use super::{Call, Def, def, value};

pub(super) fn tools() -> Vec<Def> {
    vec![
        def("check_spec", McpMode::ReadOnly, "Check an OpenAPI or AsyncAPI file of the collection: structure, references and style rules, with their line and column.", check_spec),
        def("sync_from_spec", McpMode::Write, "Bring the changes of the linked OpenAPI file into the requests. Scripts, examples and local edits stay. Without `operations`, only lists the changes.", sync_from_spec).confirmed(McpConfirm::Write),
    ]
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct CheckSpec {
    /// Such as `specs/openapi.yaml`; default: every linked file
    path: Option<String>,
}

#[derive(Serialize, JsonSchema)]
struct CheckedSpec {
    path: String,
    /// `{ code, args, level, pointer, line, column }`
    diagnostics: Value,
}

#[derive(Serialize, JsonSchema)]
struct CheckedSpecs {
    files: Vec<CheckedSpec>,
}

fn check_spec(call: &Call, input: CheckSpec) -> Result<CheckedSpecs, CoreError> {
    let tree = &call.ws.tree;
    let paths = match input.path {
        Some(path) => vec![path],
        None => {
            let links = specs::list(tree)?.links.into_iter();
            links.filter(|l| !l.missing).map(|l| l.path).collect()
        }
    };
    let files = paths
        .into_iter()
        .map(|path| {
            let report = specs::check(tree, &path, None)?;
            Ok(CheckedSpec {
                diagnostics: value(report.diagnostics),
                path,
            })
        })
        .collect::<Result<_, CoreError>>()?;
    Ok(CheckedSpecs { files })
}

#[derive(Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
struct SyncFromSpec {
    /// Linked folder path; default: the whole collection
    folder: Option<String>,
    /// `key` of each change to apply, as listed by a call without this field
    operations: Option<Vec<String>>,
}

#[derive(Serialize, JsonSchema)]
struct SyncedFromSpec {
    /// `{ added, modified, removed }`, once applied
    #[serde(skip_serializing_if = "Option::is_none")]
    applied: Option<Value>,
    /// Changes left: `{ key, kind, name, method, route, path, fields, kept }`
    changes: Value,
}

fn sync_from_spec(call: &Call, input: SyncFromSpec) -> Result<SyncedFromSpec, CoreError> {
    let folder = parent(call, input.folder)?;
    let tree = &call.ws.tree;
    let applied = match input.operations {
        Some(keys) => Some(value(specs::apply(tree, folder.as_deref(), &keys)?)),
        None => None,
    };
    Ok(SyncedFromSpec {
        applied,
        changes: value(specs::preview(tree, folder.as_deref())?),
    })
}
