//! Outils : une table, avec les schémas tirés des types d'entrée et de sortie.

mod protocols;
pub(crate) mod read;
pub(crate) mod realtime;
pub(crate) mod send;
mod specs;
mod write;

use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use rmcp::model::{JsonObject, Tool, ToolAnnotations};
use schemars::JsonSchema;
use schemars::generate::SchemaSettings;
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use uf_core::runner::{Guard, Pipeline};
use uf_core::{CoreError, EntryKind, IndexEntry};
use uf_model::collection::{McpConfirm, McpMode};

use crate::workspace::{Access, Policy, Workspace};
use crate::{Options, Shared};

/// Éléments d'une page.
const PAGE: usize = 50;

type Progress = dyn Fn(u32, u32, &str) + Send + Sync;

/// Appel d'outil en cours.
pub(crate) struct Call {
    pub shared: Arc<Shared>,
    pub ws: Arc<Workspace>,
    pub policy: Policy,
    /// `mcp:<client>`, inscrit dans l'historique.
    pub origin: String,
    /// Session MCP à laquelle appartiennent les connexions ouvertes.
    pub session: String,
    pub cancelled: Arc<AtomicBool>,
    /// Avancement : fait, total, message.
    pub progress: Box<Progress>,
}

impl Call {
    pub fn access(&self, environment: Option<&str>) -> Result<Access, CoreError> {
        self.ws.access(&self.policy, environment)
    }

    pub fn stopped(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn guard(&self, access: &Access, hosts: Option<BTreeSet<String>>) -> Guard {
        Guard {
            read_only: access.read_only,
            hosts,
        }
    }

    pub fn pipeline(&self, guard: Guard) -> Pipeline<'_> {
        self.ws
            .pipeline(guard, &self.origin, self.cancelled.clone())
    }

    /// Requête désignée par son identifiant ou son chemin.
    pub fn request(&self, wanted: &str) -> Result<IndexEntry, CoreError> {
        self.entry(wanted, EntryKind::is_request)
    }

    pub fn automation(&self, wanted: &str) -> Result<IndexEntry, CoreError> {
        self.entry(wanted, |kind| kind == EntryKind::Automation)
    }

    pub fn entry(
        &self,
        wanted: &str,
        accepts: impl Fn(EntryKind) -> bool,
    ) -> Result<IndexEntry, CoreError> {
        let path = wanted.replace('\\', "/");
        let entries = self.ws.tree.snapshot().entries;
        entries
            .into_iter()
            .find(|entry| accepts(entry.kind) && (entry.id == wanted || entry.path == path))
            .ok_or_else(|| CoreError::new("item-unknown").arg("path", wanted))
    }

    pub fn text(&self, error: &CoreError) -> String {
        self.shared.words().error(error)
    }
}

type Run = dyn Fn(&Call, Value) -> Result<Value, CoreError> + Send + Sync;

/// Outil : ce qu'il demande, ce qu'il fait.
pub(crate) struct Def {
    pub name: &'static str,
    /// Mode à partir duquel il est offert.
    pub level: McpMode,
    pub confirm: Option<McpConfirm>,
    /// Il part sur le réseau avec un environnement : un environnement protégé se
    /// confirme.
    pub sends: bool,
    description: &'static str,
    input: JsonObject,
    output: Arc<JsonObject>,
    pub run: Box<Run>,
}

fn rank(mode: McpMode) -> u8 {
    match mode {
        McpMode::ReadOnly => 0,
        McpMode::Execute => 1,
        McpMode::Write => 2,
    }
}

impl Def {
    pub fn allowed(&self, policy: &Policy) -> bool {
        rank(self.level) <= rank(policy.mode)
    }

    /// Définition montrée au client ; `several` : la collection se choisit.
    fn tool(&self, several: bool) -> Tool {
        let mut input = self.input.clone();
        if several {
            let field = json!({
                "type": "string",
                "description": "Collection name or id (see list_collections); default: the first one"
            });
            if let Some(properties) = input
                .entry("properties")
                .or_insert_with(|| json!({}))
                .as_object_mut()
            {
                properties.insert("collection".into(), field);
            }
        }
        let reads = self.level == McpMode::ReadOnly;
        let hints = ToolAnnotations::new()
            .read_only(reads)
            .destructive(matches!(self.confirm, Some(McpConfirm::Delete)))
            .open_world(self.sends);
        Tool::new(self.name, self.description, Arc::new(input))
            .with_raw_output_schema(self.output.clone())
            .with_annotations(hints)
    }
}

/// Rend un schéma lisible par les clients qui n'acceptent qu'une partie de JSON
/// Schema : un champ facultatif s'omet au lieu d'être nul, « n'importe quoi » s'écrit
/// `{}`.
fn portable(schema: &mut Value) {
    match schema {
        Value::Bool(true) => *schema = json!({}),
        Value::Object(map) => {
            if let Some(Value::Array(types)) = map.get_mut("type") {
                types.retain(|kind| kind != "null");
                if types.len() == 1 {
                    let only = types.remove(0);
                    map.insert("type".into(), only);
                }
            }
            for key in ["properties", "$defs"] {
                if let Some(Value::Object(children)) = map.get_mut(key) {
                    children.values_mut().for_each(portable);
                }
            }
            if let Some(items) = map.get_mut("items") {
                portable(items);
            }
        }
        _ => {}
    }
}

/// Schéma d'un type, sous la forme d'un objet comme l'exige MCP.
fn schema<T: JsonSchema>() -> JsonObject {
    let settings = SchemaSettings::draft2020_12().with(|s| s.inline_subschemas = true);
    let schema = settings.into_generator().into_root_schema_for::<T>();
    let mut schema = schema.to_value();
    portable(&mut schema);
    let mut object = match schema {
        Value::Object(object) => object,
        _ => JsonObject::new(),
    };
    for key in ["$schema", "title", "description"] {
        object.remove(key);
    }
    object.insert("type".into(), "object".into());
    object
}

fn def<I, O>(
    name: &'static str,
    level: McpMode,
    description: &'static str,
    run: fn(&Call, I) -> Result<O, CoreError>,
) -> Def
where
    I: DeserializeOwned + JsonSchema + 'static,
    O: Serialize + JsonSchema + 'static,
{
    Def {
        name,
        level,
        confirm: None,
        sends: false,
        description,
        input: schema::<I>(),
        output: Arc::new(schema::<O>()),
        run: Box::new(move |call, input| {
            let input = serde_json::from_value(input).map_err(|error| {
                CoreError::new("mcp-arguments").arg("message", error.to_string())
            })?;
            serde_json::to_value(run(call, input)?).map_err(|error| {
                CoreError::new("mcp-server-failed").arg("message", error.to_string())
            })
        }),
    }
}

impl Def {
    fn confirmed(mut self, confirm: McpConfirm) -> Self {
        self.confirm = Some(confirm);
        self
    }

    fn sending(mut self) -> Self {
        self.sends = true;
        self
    }
}

pub(crate) fn all() -> &'static [Def] {
    static ALL: OnceLock<Vec<Def>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all = read::tools();
        all.extend(send::tools());
        all.extend(protocols::tools());
        all.extend(realtime::tools());
        all.extend(write::tools());
        all.extend(specs::tools());
        all
    })
}

pub(crate) fn find(name: &str) -> Option<&'static Def> {
    all().iter().find(|def| def.name == name)
}

/// Outils offerts par au moins une des collections exposées.
pub(crate) fn offered(workspaces: &[Arc<Workspace>], options: &Options) -> Vec<Tool> {
    let policies: Vec<Policy> = workspaces
        .iter()
        .filter_map(|ws| ws.policy(options).ok())
        .collect();
    all()
        .iter()
        .filter(|def| policies.iter().any(|policy| def.allowed(policy)))
        .map(|def| def.tool(workspaces.len() > 1))
        .collect()
}

/// Page d'une liste ; le curseur est le rang du prochain élément.
#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Page<T> {
    items: Vec<T>,
    /// Pass it back as `cursor` to read the next page
    #[serde(skip_serializing_if = "Option::is_none")]
    next_cursor: Option<String>,
}

fn offset(cursor: Option<&str>) -> Result<usize, CoreError> {
    cursor.map_or(Ok(0), |text| {
        text.parse()
            .map_err(|_| CoreError::new("mcp-arguments").arg("message", "cursor"))
    })
}

fn page<T>(items: impl IntoIterator<Item = T>, cursor: Option<&str>) -> Result<Page<T>, CoreError> {
    let start = offset(cursor)?;
    let mut items: Vec<T> = items.into_iter().skip(start).take(PAGE + 1).collect();
    let more = items.len() > PAGE;
    items.truncate(PAGE);
    Ok(Page {
        items,
        next_cursor: more.then(|| (start + PAGE).to_string()),
    })
}

/// Valeur JSON d'un type du cœur.
pub(crate) fn value(from: impl Serialize) -> Value {
    serde_json::to_value(from).unwrap_or_default()
}

/// Définition des outils MCP offerts à l'assistant interne (plan 63).
/// Même politique que pour un client MCP ; le niveau d'écriture est signalé
/// pour que la boucle remplace ces outils par une proposition.
pub(crate) fn assistant_tools(policy: &Policy) -> Vec<uf_core::assistant::ToolSpec> {
    all()
        .iter()
        .filter(|def| def.allowed(policy))
        .map(|def| uf_core::assistant::ToolSpec {
            definition: uf_model::protocol::LlmTool {
                name: def.name.to_owned(),
                description: Some(def.description.to_owned()),
                input_schema: Some(uf_model::protocol::Any(uf_core::convert::ir::json_to_node(
                    &Value::Object(def.input.clone()),
                ))),
                extra: Default::default(),
            },
            write: def.level == McpMode::Write,
        })
        .collect()
}
