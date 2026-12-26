//! Commandes d'u-fetch, fines au-dessus d'`uf-core` et sans hôte : la coque
//! desktop et `ufetch serve` appellent les mêmes, par leur nom.
//!
//! Toute la logique vit dans `uf-core` ; ici on ne fait qu'exposer l'API à l'UI.

// Le navigateur n'offre qu'une partie des commandes : le reste y est du code mort.
#![cfg_attr(target_os = "wasi", allow(dead_code, unused_imports))]

// `#[command]` désigne ce crate par son nom.
extern crate self as uf_app;

#[cfg(not(target_os = "wasi"))]
mod agents;
#[cfg(target_os = "wasi")]
mod agents {
    //! Pas de serveur MCP dans un navigateur : rien à prévenir.
    use super::App;

    pub fn expose(_: &App) {}
    pub fn files_changed(_: &App) {}
}
mod asks;
#[cfg(not(target_os = "wasi"))]
mod assistant;
#[cfg(not(target_os = "wasi"))]
mod capture;
pub mod command;
#[cfg(not(target_os = "wasi"))]
mod mock;
pub mod page;
mod plugins;
#[cfg(not(target_os = "wasi"))]
mod typescript;

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use asks::with_questions;
use uf_app_macros::command;
use uf_core::automation::{
    self, AutoEvent, AutomationReport, Control, Launch, Resumable, RunContext, StepResponse,
};
use uf_core::body::{BodyFormat, BodyReader};
use uf_core::collections::{
    Added, CloneProgress, CollectionInfo, Collections, GlobalVariable, ImportReport, ItemRef,
};
use uf_core::db::{HistoryRow, LocalDb};
use uf_core::essential::{self, DesktopOnly, ESSENTIAL};
use uf_core::exec::cookies::{CookieDraft, CookieJar, CookieView};
use uf_core::exec::realtime::{Event as RealtimeEvent, RealtimeEngine};
use uf_core::exec::{ExecEvent, ExecId, HttpEngine};
use uf_core::git::{
    BranchRow, CommitRow, FilePatch, FileStatus, FileVersion, GitOverview, GraphPage,
    RebasePreview, ReflogEntry, RemoteRow, RepoExtras, ResetMode, RestorePreview, StashRow, TagRow,
    TodoItem,
};
use uf_core::git_semantic::{ConflictFile, FieldVersion, ItemComparison, ItemDiff, Resolution};
use uf_core::graphql::{GraphqlDiagnostic, GraphqlParts};
use uf_core::graphql_builder::{GraphqlEdit, GraphqlSelection};
use uf_core::grpc::{GrpcMessage, GrpcRequest, GrpcService, Reflected};
use uf_core::history::{HistoryDetail, HistoryPolicy, HistoryQuery};
use uf_core::i18n::{Lang, Localizer};
use uf_core::import::ImportSummary;
use uf_core::inspect::{ItemContext, Usage};
use uf_core::lint::Diagnostic;
use uf_core::load::report::{LoadComparison, LoadReport};
use uf_core::load::{self, LoadEvent, SavedLoad};
use uf_core::notes::{NoteEdit, NoteView};
use uf_core::oauth::{CallbackPage, Interaction, OAuthProgress, OAuthTokenInfo, Redirect, Session};
use uf_core::page::{self as web_page, PagePreview};
use uf_core::paths::PathCheck;
use uf_core::realtime::{ArchivedSession, Draft, Live, LiveUpdate, Realtime, SequenceRow};
use uf_core::request::{
    EffectiveAuth, ImplicitHeader, implicit_headers, item_from_json, item_to_json,
};
use uf_core::response::diff::{Change, DiffSummary, ResponseRef};
use uf_core::response::{Matches, TablePage};
use uf_core::runner::{
    Completion, Pipeline, Prepared, RunData, RunEvent, RunReport, RunRequest, SendContext, Tail,
};
use uf_core::script::ScriptPool;
use uf_core::scripts::ScriptReport;
use uf_core::search::{
    FileEdit, Match, ReplaceApplied, ReplacePlan, ReplaceSkip, ReplaceSource, SearchHit,
};
use uf_core::secret_scan::{Converted, Finding, ScanReport};
#[cfg(not(target_os = "wasi"))]
use uf_core::secrets::KeyringStore;
use uf_core::secrets::SecretStore;
use uf_core::send::{Finished, Streams};
use uf_core::settings::{
    Effective, JsonValue, Layer, SettingsFiles, SettingsStore, Watcher, from_json,
};
use uf_core::soap::{SoapDescription, SoapDiagnostic, SoapHint, SoapRequest, XmlResponse};
use uf_core::specs::{self, SpecChange, SpecKey, SpecReport, SpecSynced, SpecUpdate, Specs};
use uf_core::team::{self, TeamState};
use uf_core::theme::{Theme, ThemeInfo, ThemeSet};
use uf_core::tree::{Tree, TreeSnapshot};
use uf_core::variables::{self, EnvironmentsState, TemplatePreview};
use uf_core::watch::Watcher as TreeWatcher;
use uf_core::{CoreError, EntryKind};
use uf_model::settings::PullMode;
use uf_store::storage::FsStorage;

pub use crate::command::{App, Channel, Host, State};
use crate::command::{AppBuilder, Command, blocking};

/// Renvoie le nom et la version de l'application.
#[command]
fn app_info() -> uf_core::AppInfo {
    uf_core::app_info()
}

/// Informations techniques qu'un feedback peut joindre ; rien s'il est caché ici.
#[command]
fn feedback_info(language: String) -> Option<uf_model::feedback::FeedbackTechnical> {
    uf_core::feedback::technical(&language)
}

/// Textes du feedback qui ressemblent à un secret.
#[command]
fn feedback_check(draft: uf_model::feedback::FeedbackDraft) -> Vec<uf_core::secret_scan::Finding> {
    uf_core::feedback::check(&draft)
}

/// Envoie un feedback (clic sur « Envoyer »). `elapsed` : millisecondes de rédaction.
#[command]
async fn feedback_send(
    app: App,
    draft: uf_model::feedback::FeedbackDraft,
    elapsed: u32,
) -> Result<uf_model::feedback::FeedbackReceipt, CoreError> {
    blocking(move || uf_core::feedback::send(&app.state::<Http>().engine, draft, elapsed.into()))
        .await
}

/// L'UI est affichée et interactive. Avec `UF_BENCH=1`, l'événement est écrit
/// sur stdout pour le harnais de démarrage (`cargo xtask bench`, plan 05).
#[command]
fn ui_ready() {
    if std::env::var_os("UF_BENCH").is_some() {
        println!("UF_UI_READY");
    }
}

/// Familles de polices installées, lues hors du thread UI.
#[command]
async fn system_fonts() -> Vec<String> {
    blocking(|| Ok(uf_core::fonts::system_fonts()))
        .await
        .unwrap_or_default()
}

/// Classe les entrées de la palette `Ctrl+K` selon la requête.
#[command]
fn palette_search(query: String, items: Vec<String>) -> Vec<Match> {
    uf_core::search::fuzzy(&query, &items)
}

/// Ouvre une nouvelle fenêtre de l'application, avec une collection ouverte si
/// `collection` est donné.
#[command]
fn open_window(app: App, collection: Option<String>) -> Result<(), CoreError> {
    let page = match collection.filter(|id| id.chars().all(|c| c.is_ascii_alphanumeric())) {
        Some(id) => format!("index.html?collection={id}"),
        None => "index.html".to_owned(),
    };
    app.host().open_window(&page)
}

/// Paramètres et abonnés aux changements du fichier utilisateur.
struct Settings {
    store: Arc<SettingsStore>,
    subscribers: Mutex<Vec<Channel<Effective>>>,
    watcher: Mutex<Option<Watcher>>,
}

/// Paramètres effectifs, avec provenance et avertissements.
#[command]
fn settings_get(settings: State<'_, Settings>) -> Effective {
    settings.store.resolve().effective()
}

/// JSON Schema des paramètres (`schemas/settings.schema.json`).
#[command]
fn settings_schema() -> String {
    uf_core::settings::SCHEMA.to_owned()
}

/// Écrit une valeur dans une couche (`user` ou `collection`).
#[command]
fn settings_set(
    settings: State<'_, Settings>,
    scope: Layer,
    path: String,
    value: JsonValue,
) -> Result<Effective, CoreError> {
    Ok(settings
        .store
        .set(scope, &path, from_json(&value.0))?
        .effective())
}

/// Revient à la valeur héritée (`path` absent : toute la couche).
#[command]
fn settings_reset(
    settings: State<'_, Settings>,
    scope: Layer,
    path: Option<String>,
) -> Result<Effective, CoreError> {
    Ok(settings.store.reset(scope, path.as_deref())?.effective())
}

/// Remplace les paramètres utilisateur par un fichier YAML.
#[command]
fn settings_import(settings: State<'_, Settings>, yaml: String) -> Result<Effective, CoreError> {
    Ok(settings.store.import(&yaml)?.effective())
}

/// Texte YAML canonique d'une couche.
#[command]
fn settings_export(settings: State<'_, Settings>, scope: Layer) -> Result<String, CoreError> {
    settings.store.export(scope)
}

/// Reçoit les paramètres effectifs à chaque modification du fichier utilisateur
/// (éditeur externe, autre fenêtre).
#[command]
fn settings_watch(
    app: App,
    settings: State<'_, Settings>,
    on_change: Channel<Effective>,
) -> Result<(), CoreError> {
    settings.subscribers.lock().expect("verrou").push(on_change);
    let mut watcher = settings.watcher.lock().expect("verrou");
    if watcher.is_none() {
        let path = settings.store.user_file().to_path_buf();
        let handle = app.clone();
        let w = uf_core::settings::watch(&path, move || {
            let settings = handle.state::<Settings>();
            let effective = settings.store.resolve().effective();
            settings
                .subscribers
                .lock()
                .expect("verrou")
                .retain(|channel| channel.send(effective.clone()).is_ok());
        })
        .map_err(|e| CoreError::new("settings-watch-failed").arg("reason", e.to_string()))?;
        *watcher = Some(w);
    }
    Ok(())
}

/// Schémas de couleurs (plan 10) : dossier utilisateur, abonnés et watcher.
struct Themes {
    set: ThemeSet,
    subscribers: Mutex<Vec<Channel<Vec<ThemeInfo>>>>,
    watcher: Mutex<Option<uf_core::theme::Watcher>>,
}

/// Liste des schémas de couleurs (intégrés puis personnalisés).
#[command]
fn themes_list(themes: State<'_, Themes>) -> Vec<ThemeInfo> {
    themes.set.list()
}

/// Schéma résolu (`extends` appliqué) par son identifiant.
#[command]
fn theme_get(themes: State<'_, Themes>, name: String) -> Result<Theme, CoreError> {
    themes.set.get(&name)
}

/// Écrit un schéma utilisateur `<config>/themes/<name>.yaml`.
#[command]
fn theme_save(
    themes: State<'_, Themes>,
    name: String,
    theme: Theme,
) -> Result<ThemeInfo, CoreError> {
    themes.set.save(&name, &theme)
}

/// Supprime un schéma utilisateur.
#[command]
fn theme_delete(themes: State<'_, Themes>, name: String) -> Result<(), CoreError> {
    themes.set.remove(&name)
}

/// Texte YAML canonique d'un schéma résolu (export).
#[command]
fn theme_export(themes: State<'_, Themes>, name: String) -> Result<String, CoreError> {
    themes.set.export(&name)
}

/// Importe un thème VS Code (JSON/JSONC) sans l'enregistrer.
#[command]
fn theme_import_vscode(json: String) -> Result<Theme, CoreError> {
    uf_core::theme::from_vscode(&json)
}

/// JSON Schema des schémas de couleurs (`schemas/theme.schema.json`).
#[command]
fn theme_schema() -> String {
    uf_core::theme::SCHEMA.to_owned()
}

/// Reçoit la liste des schémas à chaque changement du dossier `<config>/themes`.
#[command]
fn themes_watch(
    app: App,
    themes: State<'_, Themes>,
    on_change: Channel<Vec<ThemeInfo>>,
) -> Result<(), CoreError> {
    themes.subscribers.lock().expect("verrou").push(on_change);
    let mut watcher = themes.watcher.lock().expect("verrou");
    if watcher.is_none() {
        let dir = themes.set.dir().to_path_buf();
        let handle = app.clone();
        let w = uf_core::theme::watch(&dir, move || {
            let themes = handle.state::<Themes>();
            let list = themes.set.list();
            themes
                .subscribers
                .lock()
                .expect("verrou")
                .retain(|channel| channel.send(list.clone()).is_ok());
        })
        .map_err(|e| CoreError::new("themes-watch-failed").arg("reason", e.to_string()))?;
        *watcher = Some(w);
    }
    Ok(())
}

/// Gestionnaire de collections et annulation du clone en cours.
struct CollectionsState {
    collections: Arc<Collections>,
    cancel: AtomicBool,
}

/// Dossier où créer ou cloner : `parent` s'il est donné, sinon `general.collections.defaultFolder`.
fn parent_dir(settings: &Settings, parent: Option<String>) -> PathBuf {
    let folder = parent.filter(|p| !p.trim().is_empty()).or_else(|| {
        settings
            .store
            .resolve()
            .settings
            .general
            .and_then(|g| g.collections)
            .and_then(|c| c.default_folder)
    });
    uf_core::collections::expand_home(folder.as_deref().unwrap_or("~/u-fetch/collections"))
}

fn write_file(path: &Path, content: impl AsRef<[u8]>) -> Result<(), CoreError> {
    std::fs::write(path, content).map_err(|e| {
        CoreError::new("io")
            .arg("path", path.display().to_string())
            .arg("message", e.to_string())
    })
}

/// Enregistre `text` là où l'utilisateur le demande ; faux s'il annule.
fn save_file(app: &App, name: &str, text: &str) -> Result<bool, CoreError> {
    let saved = app
        .host()
        .save_file(name, &mut |path| write_file(path, text))?;
    Ok(saved.is_some())
}

/// Collections connues, avec branche et état sur disque.
#[command]
async fn collections_list(app: App) -> Result<Vec<CollectionInfo>, CoreError> {
    blocking(move || app.state::<CollectionsState>().collections.list()).await
}

/// Crée une collection `name` dans `parent` (défaut : `general.collections.defaultFolder`).
#[command]
async fn collection_create(
    app: App,
    parent: Option<String>,
    name: String,
) -> Result<Added, CoreError> {
    blocking(move || {
        let dir = uf_core::collections::free_dir(&parent_dir(app.state(), parent), &name);
        app.state::<CollectionsState>()
            .collections
            .create(&dir, &name)
    })
    .await
}

/// Clone `url` dans `parent` ; progression par `on_progress`, annulable.
#[command]
async fn collection_clone(
    app: App,
    url: String,
    parent: Option<String>,
    on_progress: Channel<CloneProgress>,
) -> Result<Added, CoreError> {
    blocking(move || {
        let name = uf_core::collections::repo_name(&url);
        let dir = uf_core::collections::free_dir(&parent_dir(app.state(), parent), &name);
        let manager = app.state::<CollectionsState>();
        manager.cancel.store(false, Ordering::Relaxed);
        with_questions(&app, || {
            Collections::clone(
                &manager.collections,
                &url,
                &dir,
                |p| {
                    let _ = on_progress.send(CloneProgress::new(&name, p));
                },
                &manager.cancel,
            )
        })
    })
    .await
}

/// Annule le clone (ou l'import) en cours.
#[command]
fn collection_clone_cancel(manager: State<'_, CollectionsState>) {
    manager.cancel.store(true, Ordering::Relaxed);
}

/// Ajoute une collection existante.
#[command]
async fn collection_add(app: App, path: String) -> Result<Added, CoreError> {
    blocking(move || {
        app.state::<CollectionsState>()
            .collections
            .add(Path::new(&path))
    })
    .await
}

/// Vrai si supprimer les fichiers perdrait du travail non poussé.
#[command]
async fn collection_unpushed(app: App, id: String) -> Result<bool, CoreError> {
    blocking(move || {
        app.state::<CollectionsState>()
            .collections
            .has_unpushed(&id)
    })
    .await
}

/// Retire de la liste, et supprime le dossier si `delete_files`.
#[command]
async fn collection_remove(app: App, id: String, delete_files: bool) -> Result<(), CoreError> {
    blocking(move || {
        app.state::<CollectionsState>()
            .collections
            .remove(&id, delete_files)?;
        agents::expose(&app);
        Ok(())
    })
    .await
}

/// Nouveau dossier d'une collection introuvable.
#[command]
async fn collection_relocate(
    app: App,
    id: String,
    path: String,
) -> Result<CollectionInfo, CoreError> {
    blocking(move || {
        app.state::<CollectionsState>()
            .collections
            .relocate(&id, Path::new(&path))
    })
    .await
}

/// Couleur, étiquettes et archivage d'une collection.
#[command]
async fn collection_set(
    app: App,
    id: String,
    color: Option<String>,
    tags: Vec<String>,
    archived: bool,
) -> Result<CollectionInfo, CoreError> {
    blocking(move || {
        app.state::<CollectionsState>()
            .collections
            .set(&id, color.as_deref(), &tags, archived)
    })
    .await
}

/// Ajoute ou retire un favori ; renvoie le nouvel état.
/// Approuve (ou non) l'exécution des scripts d'une collection (plan 26).
#[command]
async fn collection_trust(
    app: App,
    id: String,
    trusted: bool,
) -> Result<CollectionInfo, CoreError> {
    blocking(move || {
        app.state::<CollectionsState>()
            .collections
            .set_trusted(&id, trusted)
    })
    .await
}

#[command]
fn favorite_toggle(manager: State<'_, CollectionsState>, item: ItemRef) -> Result<bool, CoreError> {
    manager.collections.toggle_favorite(&item)
}

/// Favoris, dans l'ordre de l'utilisateur.
#[command]
fn favorites_list(manager: State<'_, CollectionsState>) -> Result<Vec<ItemRef>, CoreError> {
    manager.collections.favorites()
}

/// Range les favoris dans l'ordre donné.
#[command]
fn favorites_reorder(
    manager: State<'_, CollectionsState>,
    order: Vec<ItemRef>,
) -> Result<Vec<ItemRef>, CoreError> {
    manager.collections.reorder_favorites(&order)
}

/// Éléments ouverts récemment.
#[command]
fn recents_list(manager: State<'_, CollectionsState>) -> Result<Vec<ItemRef>, CoreError> {
    manager.collections.recents()
}

/// Note l'ouverture d'une collection ou d'un élément.
#[command]
fn collection_opened(manager: State<'_, CollectionsState>, item: ItemRef) -> Result<(), CoreError> {
    manager.collections.opened(&item)
}

/// Liste des collections en YAML.
#[command]
async fn collections_export(app: App) -> Result<String, CoreError> {
    blocking(move || app.state::<CollectionsState>().collections.export()).await
}

/// Importe une liste ; les collections absentes sont reclonées dans `general.collections.defaultFolder`.
#[command]
async fn collections_import(
    app: App,
    yaml: String,
    on_progress: Channel<CloneProgress>,
) -> Result<ImportReport, CoreError> {
    blocking(move || {
        let into = parent_dir(app.state(), None);
        let manager = app.state::<CollectionsState>();
        manager.cancel.store(false, Ordering::Relaxed);
        manager.collections.import(
            &yaml,
            &into,
            |name, p| {
                let _ = on_progress.send(CloneProgress::new(name, p));
            },
            &manager.cancel,
        )
    })
    .await
}

/// État de l'interface (onglets, panneaux) enregistré sous `key`.
#[command]
fn ui_state_get(
    manager: State<'_, CollectionsState>,
    key: String,
) -> Result<Option<String>, CoreError> {
    manager.collections.ui_state(&key)
}

#[command]
fn ui_state_set(
    manager: State<'_, CollectionsState>,
    key: String,
    value: String,
) -> Result<(), CoreError> {
    manager.collections.set_ui_state(&key, &value)
}

/// Fenêtres abonnées à l'arbre d'une collection.
type Subscribers = Arc<Mutex<Vec<Channel<TreeSnapshot>>>>;

/// Collection ouverte : arbre, surveillance du disque et abonnés.
struct OpenTree {
    tree: Arc<Tree>,
    subscribers: Subscribers,
    _watcher: Option<TreeWatcher>,
}

/// Collections ouvertes (par id) et annulation de la recherche en cours.
#[derive(Default)]
struct Trees {
    open: Mutex<HashMap<String, OpenTree>>,
    search_cancel: AtomicBool,
}

fn broadcast(subscribers: &Mutex<Vec<Channel<TreeSnapshot>>>, snapshot: &TreeSnapshot) {
    subscribers
        .lock()
        .expect("verrou")
        .retain(|channel| channel.send(snapshot.clone()).is_ok());
}

/// Ouvre la collection `id` si besoin (cache, réconciliation, surveillance) ;
/// `subscriber` reçoit l'arbre tout de suite puis à chaque changement.
pub(crate) fn open_tree(
    app: &App,
    id: &str,
    subscriber: Option<Channel<TreeSnapshot>>,
) -> Result<(Arc<Tree>, Subscribers), CoreError> {
    let trees = app.state::<Trees>();
    let mut open = trees.open.lock().expect("verrou");
    if let Some(existing) = open.get(id) {
        if let Some(channel) = subscriber {
            let _ = channel.send(existing.tree.snapshot());
            existing.subscribers.lock().expect("verrou").push(channel);
        }
        return Ok((existing.tree.clone(), existing.subscribers.clone()));
    }
    let row = app.state::<CollectionsState>().collections.row(id)?;
    let tree = Arc::new(Tree::open(Path::new(&row.path)));
    let subscribers = Arc::new(Mutex::new(Vec::new()));
    if let Some(channel) = subscriber {
        // Arbre du cache d'abord, s'il y en a un, puis l'arbre réconcilié.
        let cached = tree.snapshot();
        if !cached.entries.is_empty() {
            let _ = channel.send(cached);
        }
        subscribers.lock().expect("verrou").push(channel);
    }
    tree.reconcile()?;
    broadcast(&subscribers, &tree.snapshot());
    let (watched, handle) = (subscribers.clone(), app.clone());
    let watcher = tree
        .watch(move |snapshot| {
            broadcast(&watched, &snapshot);
            agents::files_changed(&handle);
        })
        .ok();
    open.insert(
        id.to_owned(),
        OpenTree {
            tree: tree.clone(),
            subscribers: subscribers.clone(),
            _watcher: watcher,
        },
    );
    drop(open);
    agents::expose(app);
    Ok((tree, subscribers))
}

/// Applique une opération sur l'arbre de la collection, puis diffuse l'arbre.
async fn tree_edit<T: Send + 'static>(
    app: App,
    id: String,
    run: impl FnOnce(&Tree) -> Result<T, CoreError> + Send + 'static,
) -> Result<T, CoreError> {
    blocking(move || {
        let (tree, subscribers) = open_tree(&app, &id, None)?;
        let result = run(&tree);
        broadcast(&subscribers, &tree.snapshot());
        agents::files_changed(&app);
        result
    })
    .await
}

/// Ouvre une collection : `on_event` reçoit l'arbre (cache, puis disque, puis
/// chaque modification externe).
#[command]
async fn collection_open(
    app: App,
    id: String,
    on_event: Channel<TreeSnapshot>,
) -> Result<(), CoreError> {
    blocking(move || open_tree(&app, &id, Some(on_event)).map(drop)).await
}

/// Crée un dossier ou une requête à la fin de `parent` (`null` : racine). Renvoie son chemin.
#[command]
async fn item_create(
    app: App,
    collection_id: String,
    kind: EntryKind,
    parent: Option<String>,
    name: String,
) -> Result<String, CoreError> {
    tree_edit(app, collection_id, move |t| {
        t.create(kind, parent.as_deref(), &name)
    })
    .await
}

/// Renomme un élément (nom et fichier). Renvoie le nouveau chemin.
#[command]
async fn item_rename(
    app: App,
    collection_id: String,
    path: String,
    name: String,
) -> Result<String, CoreError> {
    tree_edit(app, collection_id, move |t| t.rename(&path, &name)).await
}

/// Copie un élément sous le nom `name`, juste après lui. Renvoie le chemin de la copie.
#[command]
async fn item_duplicate(
    app: App,
    collection_id: String,
    path: String,
    name: String,
) -> Result<String, CoreError> {
    tree_edit(app, collection_id, move |t| t.duplicate(&path, &name)).await
}

/// Supprime un élément (un dossier avec son contenu).
#[command]
async fn item_delete(app: App, collection_id: String, path: String) -> Result<(), CoreError> {
    tree_edit(app, collection_id, move |t| t.delete(&path)).await
}

/// Place un élément à `position` parmi les enfants de `parent`. Renvoie son chemin.
#[command]
async fn item_move(
    app: App,
    collection_id: String,
    path: String,
    parent: Option<String>,
    position: u32,
) -> Result<String, CoreError> {
    tree_edit(app, collection_id, move |t| {
        t.move_to(&path, parent.as_deref(), position as usize)
    })
    .await
}

/// Contenu d'une requête (`.req.yaml`, `.soap.yaml`), en JSON.
#[command]
async fn request_read(
    app: App,
    collection_id: String,
    path: String,
) -> Result<JsonValue, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        Ok(JsonValue(item_to_json(&tree.read_request(&path)?)))
    })
    .await
}

/// Enregistre une requête éditée (forme canonique), puis diffuse l'arbre.
#[command]
async fn request_save(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
) -> Result<(), CoreError> {
    tree_edit(app, collection_id, move |t| {
        t.save_item(&path, item_from_json(&path, &request.0)?)
    })
    .await
}

/// Ce qui entoure un brouillon : auth et en-têtes hérités, remarques avant l'envoi.
#[command]
async fn item_context(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
) -> Result<ItemContext, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let item = item_from_json(&path, &request.0)?;
        let variables = load_variables(&app, &tree, &collection_id, &path)?;
        uf_core::inspect::context(
            tree.storage(),
            tree.root(),
            &path,
            &item,
            &app.state::<Settings>().store,
            &variables,
            &uf_core::secret_scan::allowlist(tree.storage()),
        )
    })
    .await
}

/// Ce que la version web ne sait pas faire de ce brouillon.
#[command]
async fn request_desktop_only(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
) -> Result<DesktopOnly, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let item = item_from_json(&path, &request.0)?;
        let settings = &app.state::<Settings>().store;
        essential::desktop_only(tree.storage(), tree.root(), &path, &item, settings)
    })
    .await
}

/// Automatisations, tests de charge et requêtes qui citent un élément.
#[command]
async fn item_usages(
    app: App,
    collection_id: String,
    path: String,
) -> Result<Vec<Usage>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::inspect::used_by(&tree, &path)
    })
    .await
}

/// Notes d'équipe de la collection, avec leur auteur et leur date d'après git.
#[command]
async fn notes_list(app: App, collection_id: String) -> Result<Vec<NoteView>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::notes::list(&tree)
    })
    .await
}

/// Écrit une note, une réponse, ou modifie une note existante. Renvoie son identifiant.
#[command]
async fn note_save(app: App, collection_id: String, note: NoteEdit) -> Result<String, CoreError> {
    tree_edit(app, collection_id, move |t| uf_core::notes::save(t, note)).await
}

/// Supprime une note et ses réponses.
#[command]
async fn note_delete(app: App, collection_id: String, id: String) -> Result<(), CoreError> {
    tree_edit(app, collection_id, move |t| uf_core::notes::delete(t, &id)).await
}

/// Auteurs du dépôt, les plus actifs d'abord ; vide hors d'un dépôt.
#[command]
async fn git_people(app: App, collection_id: String) -> Result<Vec<String>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        if uf_core::git::toplevel(tree.root()).is_none() {
            return Ok(Vec::new());
        }
        uf_core::git::people(tree.root())
    })
    .await
}

/// Description en markdown d'un dossier (`null` : la collection).
#[command]
async fn folder_docs(
    app: App,
    collection_id: String,
    path: Option<String>,
) -> Result<String, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        tree.folder_docs(path.as_deref())
    })
    .await
}

/// Enregistre la description d'un dossier (`null` : la collection).
#[command]
async fn folder_docs_save(
    app: App,
    collection_id: String,
    path: Option<String>,
    docs: String,
) -> Result<(), CoreError> {
    tree_edit(app, collection_id, move |t| {
        t.save_folder_docs(path.as_deref(), &docs)
    })
    .await
}

/// Ce brouillon vérifie-t-il le certificat du serveur ? Réglage hérité compris.
#[command]
async fn request_verifies_tls(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
) -> Result<bool, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let item = item_from_json(&path, &request.0)?;
        let effective = tree.effective(&path, &item, &app.state::<Settings>().store)?;
        Ok(effective.settings.verify_tls.unwrap_or(true))
    })
    .await
}

/// Headers que l'envoi ajoutera à ce brouillon (affichés grisés).
#[command]
async fn request_implicit_headers(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
) -> Result<Vec<ImplicitHeader>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let item = item_from_json(&path, &request.0)?;
        let effective = {
            let settings = &app.state::<Settings>().store;
            tree.effective(&path, &item, settings)?
        };
        let loaded = load_variables(&app, &tree, &collection_id, &path)?;
        let rendered = uf_core::request::render_variables(&effective, &loaded)?;
        Ok(implicit_headers(&rendered))
    })
    .await
}

/// Pool des scripts (plan 26) : un runtime QuickJS par thread, créé au premier script.
struct Scripting {
    pool: Arc<ScriptPool>,
}

/// Dépendances d'un envoi complet au-dessus de l'état de l'application
/// (`uf_core::runner`) : la logique vit dans le cœur, pas ici.
fn pipeline<'a>(app: &'a App, tree: &'a Tree, collection_id: &str) -> Pipeline<'a> {
    let handle = app.clone();
    Pipeline {
        tree,
        settings: &app.state::<Settings>().store,
        collections: Some(&app.state::<CollectionsState>().collections),
        pool: &app.state::<Scripting>().pool,
        secrets: app.state::<AppSecrets>().store.as_ref(),
        send: Arc::new(move |request| uf_core::send::wait(&handle.state::<Http>().engine, request)),
        realtime: Some(app.state::<LiveSessions>().realtime.clone()),
        collection_id: collection_id.to_owned(),
        overrides: Default::default(),
    }
}

/// Requête résolue d'un brouillon (`item`) du fichier `path`. Avec `channel`,
/// les scripts pre-request s'exécutent (collection approuvée) et leurs bilans
/// partent sur ce canal ; `script-skipped` si le script annule l'envoi.
fn prepare_send(
    app: &App,
    tree: &Tree,
    collection_id: &str,
    path: &str,
    item: &uf_core::Item,
    channel: Option<&Channel<ScriptReport>>,
) -> Result<Prepared, CoreError> {
    if ESSENTIAL {
        let settings = &app.state::<Settings>().store;
        essential::check(tree.storage(), tree.root(), path, item, settings)?;
    }
    let context = SendContext {
        scripts: channel.is_some(),
        ..SendContext::default()
    };
    let prepared =
        pipeline(app, tree, collection_id).prepare(path, item, &context, &mut |report| {
            if let Some(channel) = channel {
                let _ = channel.send(report);
            }
        })?;
    if prepared.skip {
        return Err(CoreError::new("script-skipped"));
    }
    Ok(prepared)
}

/// Envoie `prepared` ; à la fin, scripts post-response, validations, cookies et
/// historique passent par `uf_core::runner::complete`, hors du chemin d'envoi.
fn dispatch_to(
    app: &App,
    tree: &Tree,
    collection_id: String,
    item_id: String,
    prepared: Prepared,
    channel: Option<Channel<ScriptReport>>,
    on_event: impl Fn(ExecEvent) + Clone + Send + 'static,
) -> ExecId {
    let Prepared {
        mut resolved,
        tail,
        oauth,
        ..
    } = prepared;
    resolved.inspect = Some(tail.secret_values.clone());
    let then = Unfinished {
        collection_id,
        item_id,
        tail: Arc::new(Mutex::new(Some(tail))),
    };
    launch(app, tree, resolved, oauth, then, channel, on_event)
}

/// Envoie `resolved` ; `then` : ce qui se fait de sa réponse.
fn launch(
    app: &App,
    tree: &Tree,
    resolved: uf_core::exec::ResolvedRequest,
    oauth: Option<uf_core::runner::AttachedToken>,
    then: Unfinished,
    channel: Option<Channel<ScriptReport>>,
    on_event: impl Fn(ExecEvent) + Clone + Send + 'static,
) -> ExecId {
    let policy = {
        let settings = app.state::<Settings>();
        HistoryPolicy::from_resolved(&settings.store.resolve_for(tree.root(), Vec::new()))
    };
    let root = tree.root().to_path_buf();
    let http = app.state::<Http>();
    let store = http.engine.store().clone();
    let handle = app.clone();
    let finished = move |sent: Finished| {
        // Absente si une autre suite est déjà arrivée au bout.
        let Some(mut tail) = then.tail.lock().expect("verrou").take() else {
            return;
        };
        tail.secret_values.extend(sent.renewed_token);
        let body = uf_core::runner::body_to_complete(&store, sent.exec_id, &sent.meta);
        let completed = uf_core::runner::complete(
            Completion {
                root: &root,
                db: None,
                collections: Some(&handle.state::<CollectionsState>().collections),
                pool: &handle.state::<Scripting>().pool,
                policy,
                collection_id: &then.collection_id,
                item_id: &then.item_id,
                run_id: None,
                exec_id: sent.exec_id,
                request: &sent.request,
                meta: &sent.meta,
                body: &body,
                tail,
            },
            &mut |report| {
                if let Some(channel) = &channel {
                    let _ = channel.send(report);
                }
            },
        );
        if let Some(tail) = completed.unfinished {
            let http = handle.state::<Http>();
            let mut unfinished = http.unfinished.lock().expect("verrou");
            // Un body libéré n'a plus de suite.
            unfinished.retain(|id, _| store.len(*id).is_some());
            *then.tail.lock().expect("verrou") = Some(tail);
            unfinished.insert(sent.exec_id, then);
            http.stopped.notify_all();
        }
    };
    http.streams.send(resolved, oauth, on_event, finished)
}

/// [`dispatch_to`] avec un canal Tauri ordinaire.
#[allow(clippy::too_many_arguments)]
fn dispatch(
    app: &App,
    tree: &Tree,
    collection_id: String,
    item_id: String,
    prepared: Prepared,
    channel: Option<Channel<ScriptReport>>,
    on_event: Channel<ExecEvent>,
) -> ExecId {
    dispatch_to(
        app,
        tree,
        collection_id,
        item_id,
        prepared,
        channel,
        move |event| {
            let _ = on_event.send(event);
        },
    )
}

/// Envoie le brouillon `request` du fichier `path` ; rend l'`ExecId` aussitôt,
/// les événements arrivent par `on_event` et le body se lit par `uf://body/{id}`.
#[command]
async fn request_send(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
    save: bool,
    on_event: Channel<ExecEvent>,
    on_scripts: Channel<ScriptReport>,
) -> Result<ExecId, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let item = item_from_json(&path, &request.0)?;
        let mut prepared =
            prepare_send(&app, &tree, &collection_id, &path, &item, Some(&on_scripts))?;
        attend(&app, &tree, save, &mut prepared.resolved.reception);
        let item_id = request
            .0
            .get("id")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .to_owned();
        Ok(dispatch(
            &app,
            &tree,
            collection_id,
            item_id,
            prepared,
            Some(on_scripts),
            on_event,
        ))
    })
    .await
}

/// Quelqu'un regarde cet envoi : il répondra avant un gros fichier, et une réponse
/// interrompue est gardée. `save` : la question se pose toujours.
fn attend(app: &App, tree: &Tree, save: bool, reception: &mut uf_core::exec::Reception) {
    let settings = app.state::<Settings>();
    let resolved = settings.store.resolve_for(tree.root(), Vec::new());
    let limit = resolved
        .settings
        .response
        .as_ref()
        .and_then(|response| response.warn_over_mb)
        .filter(|mb| *mb > 0)
        .map(|mb| u64::from(mb) * 1024 * 1024);
    reception.attended = true;
    reception.ask_over = if save { Some(0) } else { limit };
}

/// Ce qui reste à faire d'un envoi une fois sa réponse complète. Partagé : une
/// suite refusée peut être redemandée.
#[derive(Clone)]
struct Unfinished {
    collection_id: String,
    item_id: String,
    tail: Arc<Mutex<Option<uf_core::runner::Tail>>>,
}

/// Reçoit en mémoire le gros fichier annoncé par `ExecEvent::Large`.
#[command]
fn request_accept(http: State<'_, Http>, exec_id: ExecId) {
    http.engine.accept(exec_id, None);
}

/// Reçoit le gros fichier annoncé directement dans un fichier choisi ; rend son
/// emplacement une fois complet, `None` si personne n'a choisi.
#[command]
async fn request_receive(
    app: App,
    exec_id: ExecId,
    name: String,
) -> Result<Option<String>, CoreError> {
    blocking(move || {
        let http = app.state::<Http>();
        app.host().save_file(&name, &mut |path| {
            let (done, news) = std::sync::mpsc::channel();
            let destination = uf_core::exec::Destination {
                path: path.to_path_buf(),
                done,
            };
            http.engine.accept(exec_id, Some(destination));
            // L'émetteur disparaît avec un envoi interrompu.
            news.recv()
                .unwrap_or_else(|_| Err(CoreError::new("request-cancelled")))
        })
    })
    .await
}

/// Demande la suite de la réponse interrompue `exec_id` ; rend le nouvel envoi.
#[command]
async fn request_continue(
    app: App,
    exec_id: ExecId,
    save: bool,
    on_event: Channel<ExecEvent>,
    on_scripts: Channel<ScriptReport>,
) -> Result<ExecId, CoreError> {
    blocking(move || {
        let http = app.state::<Http>();
        let lost = || CoreError::new("response-gone");
        // L'historique s'écrit juste après l'interruption : la suite peut l'attendre.
        let then = {
            let unfinished = http.unfinished.lock().expect("verrou");
            let (unfinished, _) = http
                .stopped
                .wait_timeout_while(unfinished, std::time::Duration::from_secs(5), |all| {
                    !all.contains_key(&exec_id)
                })
                .expect("verrou");
            unfinished.get(&exec_id).cloned().ok_or_else(lost)?
        };
        let mut resolved = http.engine.unfinished(exec_id).ok_or_else(lost)?;
        let (tree, _) = open_tree(&app, &then.collection_id, None)?;
        attend(&app, &tree, save, &mut resolved.reception);
        let channel = Some(on_scripts);
        Ok(launch(
            &app,
            &tree,
            resolved,
            None,
            then,
            channel,
            move |event| {
                let _ = on_event.send(event);
            },
        ))
    })
    .await
}

/// Sessions temps réel ouvertes par l'interface (plan 41).
struct LiveSessions {
    realtime: Realtime,
    open: Mutex<HashMap<u32, Arc<Live>>>,
}

impl LiveSessions {
    fn get(&self, session: u32) -> Result<Arc<Live>, CoreError> {
        let open = self.open.lock().expect("verrou");
        open.get(&session)
            .cloned()
            .ok_or_else(|| CoreError::new("realtime-not-open"))
    }
}

/// Ouvre la session du brouillon `request` ; rend son identifiant aussitôt, les
/// nouvelles arrivent par `on_update`.
#[command]
async fn realtime_open(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
    replay: Option<f64>,
    on_update: Channel<LiveUpdate>,
) -> Result<u32, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let mut item = item_from_json(&path, &request.0)?;
        if let Some(id) = replay {
            uf_core::realtime::replay(tree.root(), id, &mut item)?;
        }
        let policy = {
            let settings = app.state::<Settings>();
            HistoryPolicy::from_resolved(&settings.store.resolve_for(tree.root(), Vec::new()))
        };
        let sessions = app.state::<LiveSessions>();
        let live = uf_core::realtime::open(
            &pipeline(&app, &tree, &collection_id),
            &path,
            &item,
            &SendContext::default(),
            policy,
            Arc::new(move |update| {
                let _ = on_update.send(update);
            }),
        )?;
        let id = live.session().id();
        let mut open = sessions.open.lock().expect("verrou");
        open.retain(|_, live| !live.session().state().is_over());
        open.insert(id, live);
        Ok(id)
    })
    .await
}

/// Envoie un message (`{ kind, value }`) ; rend son numéro dans le journal.
#[command]
async fn realtime_send(app: App, session: u32, message: JsonValue) -> Result<u32, CoreError> {
    blocking(move || {
        let live = app.state::<LiveSessions>().get(session)?;
        live.send(&Draft::from_json(&message.0)?)
    })
    .await
}

#[command]
async fn realtime_close(
    app: App,
    session: u32,
    code: u16,
    reason: String,
) -> Result<(), CoreError> {
    if let Ok(live) = app.state::<LiveSessions>().get(session) {
        live.session().close(code, &reason);
    }
    Ok(())
}

/// Sessions archivées d'une requête, de la plus récente à la plus ancienne.
#[command]
async fn realtime_archive(
    app: App,
    collection_id: String,
    item_id: String,
) -> Result<Vec<ArchivedSession>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::realtime::archive(tree.root(), &item_id)
    })
    .await
}

/// Messages d'une session archivée, après le numéro `after`.
#[command]
async fn realtime_events(
    app: App,
    collection_id: String,
    id: f64,
    after: u32,
    limit: u32,
) -> Result<Vec<RealtimeEvent>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::realtime::archived_events(tree.root(), id, after, limit)
    })
    .await
}

/// Aligne les messages de deux sessions archivées.
#[command]
async fn realtime_compare(
    app: App,
    collection_id: String,
    left: f64,
    right: f64,
) -> Result<Vec<SequenceRow>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::realtime::compare(tree.root(), left, right)
    })
    .await
}

/// Enregistre une session archivée (`jsonl`, `csv`, `har`) dans un fichier choisi.
#[command]
async fn realtime_export(
    app: App,
    collection_id: String,
    id: f64,
    format: String,
) -> Result<bool, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let text = uf_core::realtime::export(tree.root(), id, &format)?;
        save_file(&app, &format!("session.{format}"), &text)
    })
    .await
}

/// Session de watch en cours (plan 40) : son drapeau d'arrêt et son fil.
struct WatchSession {
    cancel: Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

/// Exécutions du runner en cours ou terminées (plan 30).
#[derive(Default)]
struct Runs {
    /// Drapeau d'annulation par exécution en cours.
    cancels: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// Rapport des exécutions terminées, pour `run_report`.
    reports: Mutex<HashMap<String, RunReport>>,
    /// Pilotage des automatisations en cours, par automatisation (plan 31).
    automations: Mutex<HashMap<String, Arc<Control>>>,
    /// Sorties de la dernière exécution, en mémoire seulement : elles peuvent
    /// contenir des secrets.
    contexts: Mutex<HashMap<String, RunContext>>,
    /// Sessions du mode watch en cours, par identifiant (plan 40).
    watches: Mutex<HashMap<String, WatchSession>>,
}

/// Lance une exécution de collection ; rend son `run_id` aussitôt, les
/// événements arrivent par `on_event` et le rapport par `run_report`.
#[command]
async fn run_start(
    app: App,
    collection_id: String,
    request: RunRequest,
    on_event: Channel<RunEvent>,
) -> Result<String, CoreError> {
    let run_id = uf_core::collections::new_id();
    let (tree, _) = {
        let app = app.clone();
        let id = collection_id.clone();
        blocking(move || open_tree(&app, &id, None)).await?
    };
    let plan = uf_core::runner::build_plan(&tree, &request)?;
    let cancel = Arc::new(AtomicBool::new(false));
    app.state::<Runs>()
        .cancels
        .lock()
        .expect("verrou")
        .insert(run_id.clone(), cancel.clone());
    let handle = app.clone();
    let id = run_id.clone();
    std::thread::spawn(move || {
        let report = {
            let pipeline = pipeline(&handle, &tree, &collection_id);
            uf_core::runner::run(&pipeline, &plan, &id, cancel, Arc::default(), |event| {
                let _ = on_event.send(event.clone());
            })
        };
        let runs = handle.state::<Runs>();
        runs.cancels.lock().expect("verrou").remove(&id);
        runs.reports.lock().expect("verrou").insert(id, report);
    });
    Ok(run_id)
}

/// Clé d'une automatisation dans [`Runs`].
fn automation_key(collection_id: &str, automation_id: &str) -> String {
    format!("{collection_id}/{automation_id}")
}

/// Automatisation au format du fichier, pour l'éditeur.
#[command]
async fn automation_read(
    app: App,
    collection_id: String,
    path: String,
) -> Result<JsonValue, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        Ok(JsonValue(automation::to_draft(
            &tree.read_automation(&path)?,
        )))
    })
    .await
}

/// Enregistre une automatisation éditée (forme canonique).
#[command]
async fn automation_save(
    app: App,
    collection_id: String,
    path: String,
    draft: JsonValue,
) -> Result<(), CoreError> {
    tree_edit(app, collection_id, move |t| {
        let automation = automation::from_draft(&draft.0)?;
        t.save_item(&path, uf_core::Item::Automation(automation))
    })
    .await
}

/// Première erreur du brouillon (références, extracteurs, expressions), sinon rien.
#[command]
async fn automation_check(draft: JsonValue) -> Result<(), CoreError> {
    blocking(move || automation::check(&automation::from_draft(&draft.0)?)).await
}

/// Lancement d'une automatisation.
#[derive(serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
struct AutomationStart {
    inputs: HashMap<String, String>,
    /// Commence à cette étape, avec les sorties de l'exécution précédente.
    from_step: Option<String>,
    /// Se met en pause avant la première étape.
    step_by_step: bool,
    /// Repart de la page où une pagination s'est interrompue.
    resume: bool,
}

/// Exécute un brouillon et rend son rapport à la fin ; les événements arrivent
/// par `on_event`.
#[command]
async fn automation_run(
    app: App,
    collection_id: String,
    draft: JsonValue,
    start: AutomationStart,
    on_event: Channel<AutoEvent>,
) -> Result<AutomationReport, CoreError> {
    blocking(move || {
        let automation = automation::from_draft(&draft.0)?;
        automation::check(&automation)?;
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let runs = app.state::<Runs>();
        let key = automation_key(&collection_id, &automation.id);
        let control = Arc::new(Control::new());
        if start.step_by_step {
            control.pause();
        }
        match runs.automations.lock().expect("verrou").entry(key.clone()) {
            Entry::Occupied(_) => return Err(CoreError::new("automation-running")),
            Entry::Vacant(slot) => slot.insert(control.clone()),
        };
        let _running = Running { runs, key: &key };
        let context = runs
            .contexts
            .lock()
            .expect("verrou")
            .get(&key)
            .filter(|_| start.from_step.is_some())
            .cloned()
            .unwrap_or_default();
        let mut launch = Launch {
            run_id: uf_core::collections::new_id(),
            inputs: start.inputs,
            from_step: start.from_step,
            context,
            resume: None,
        };
        if start.resume {
            launch.resume = automation::resume_point(&tree, &automation, &launch, None)?;
        }
        let mut pipeline = pipeline(&app, &tree, &collection_id);
        let (handle, stopping) = (app.clone(), control.clone());
        pipeline.send = Arc::new(move |request| {
            let engine = &handle.state::<Http>().engine;
            uf_core::send::wait_unless(engine, request, &|| stopping.stopped())
        });
        let (report, context) = automation::execute(
            &pipeline,
            &automation,
            launch,
            None,
            &control,
            &mut |event| {
                let _ = on_event.send(event.clone());
            },
        )?;
        runs.contexts
            .lock()
            .expect("verrou")
            .insert(key.clone(), context);
        runs.reports
            .lock()
            .expect("verrou")
            .insert(report.run_id.clone(), report.to_run_report());
        Ok(report)
    })
    .await
}

/// Libère l'automatisation même si son exécution échoue ou panique.
struct Running<'a> {
    runs: &'a Runs,
    key: &'a str,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        if let Ok(mut automations) = self.runs.automations.lock() {
            automations.remove(self.key);
        }
    }
}

/// Action sur une automatisation en cours.
#[derive(Clone, Copy, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
enum AutomationAction {
    Pause,
    Resume,
    /// Exécute une étape, puis se remet en pause.
    Step,
    Stop,
}

#[command]
fn automation_control(
    runs: State<'_, Runs>,
    collection_id: String,
    automation_id: String,
    action: AutomationAction,
) {
    let key = automation_key(&collection_id, &automation_id);
    if let Some(control) = runs.automations.lock().expect("verrou").get(&key) {
        match action {
            AutomationAction::Pause => control.pause(),
            AutomationAction::Resume => control.resume(),
            AutomationAction::Step => control.step(),
            AutomationAction::Stop => control.stop(),
        }
    }
}

/// Dernières exécutions, de la plus récente à la plus ancienne.
#[command]
async fn automation_runs(
    app: App,
    collection_id: String,
    automation_id: String,
) -> Result<Vec<AutomationReport>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        automation::past_runs(&tree, &automation_id)
    })
    .await
}

/// Pagination interrompue que l'automatisation peut reprendre.
#[command]
async fn automation_resumable(
    app: App,
    collection_id: String,
    automation_id: String,
) -> Result<Option<Resumable>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        automation::resumable(&tree, &automation_id)
    })
    .await
}

/// Vrai si un fichier de sortie finirait dans un commit de la collection.
#[command]
async fn output_tracked(app: App, collection_id: String, file: String) -> Result<bool, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        Ok(uf_core::output::is_tracked(tree.storage(), &file))
    })
    .await
}

/// Ajoute le dossier d'un fichier de sortie à `.gitignore`.
#[command]
async fn output_ignore(app: App, collection_id: String, file: String) -> Result<(), CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::output::ignore(tree.storage(), &file)
    })
    .await
}

/// Réponse mémorisée d'une étape, secrets masqués.
#[command]
fn automation_response(
    runs: State<'_, Runs>,
    collection_id: String,
    automation_id: String,
    step: String,
) -> Option<StepResponse> {
    let key = automation_key(&collection_id, &automation_id);
    let contexts = runs.contexts.lock().expect("verrou");
    automation::step_response(contexts.get(&key)?, &step)
}

/// Demande l'arrêt d'une exécution ; elle s'arrête avant la requête suivante.
#[command]
fn run_cancel(runs: State<'_, Runs>, run_id: String) {
    if let Some(cancel) = runs.cancels.lock().expect("verrou").get(&run_id) {
        cancel.store(true, Ordering::Relaxed);
    }
}

/// Tests de charge enregistrés et rapports gardés d'une collection (plan 62).
#[derive(serde::Serialize, specta::Type)]
struct LoadState {
    saved: Vec<SavedLoad>,
    /// Du plus récent au plus ancien.
    past: Vec<LoadReport>,
}

#[command]
async fn load_state(app: App, collection_id: String) -> Result<LoadState, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        Ok(LoadState {
            saved: load::saved(&tree),
            past: load::past(&tree),
        })
    })
    .await
}

/// Enregistre un test dans `path`, ou dans un nouveau fichier ; rend le chemin.
#[command]
async fn load_save(
    app: App,
    collection_id: String,
    path: Option<String>,
    draft: JsonValue,
) -> Result<String, CoreError> {
    tree_edit(app, collection_id, move |tree| {
        load::save(tree, &draft.0, path.as_deref())
    })
    .await
}

/// Supprime un test enregistré.
#[command]
async fn load_delete(app: App, collection_id: String, path: String) -> Result<(), CoreError> {
    tree_edit(app, collection_id, move |tree| load::delete(tree, &path)).await
}

/// Lance un test de charge ; rend son identifiant aussitôt (voir `run_cancel`),
/// l'avancement et le rapport arrivent par `on_event`.
#[command]
async fn load_start(
    app: App,
    collection_id: String,
    draft: JsonValue,
    label: Option<String>,
    on_event: Channel<LoadEvent>,
) -> Result<String, CoreError> {
    let test = load::from_draft(&draft.0)?;
    let run_id = uf_core::collections::new_id();
    let (tree, _) = {
        let app = app.clone();
        let id = collection_id.clone();
        blocking(move || open_tree(&app, &id, None)).await?
    };
    let cancel = Arc::new(AtomicBool::new(false));
    app.state::<Runs>()
        .cancels
        .lock()
        .expect("verrou")
        .insert(run_id.clone(), cancel.clone());
    let id = run_id.clone();
    std::thread::spawn(move || {
        let ran = load::run(
            &pipeline(&app, &tree, &collection_id),
            &test,
            label,
            &cancel,
            &mut |batch| {
                let _ = on_event.send(LoadEvent::Progress {
                    batch: batch.clone(),
                });
            },
        );
        app.state::<Runs>()
            .cancels
            .lock()
            .expect("verrou")
            .remove(&id);
        // Un rapport qui n'a pas pu être gardé est un échec : il manquerait aux
        // comparaisons.
        let event = match ran.and_then(|report| load::keep(&tree, &report).map(|()| report)) {
            Ok(report) => LoadEvent::Finished {
                report: Box::new(report),
            },
            Err(error) => LoadEvent::Failed { error },
        };
        let _ = on_event.send(event);
    });
    Ok(run_id)
}

/// Compare deux rapports gardés ; `tolerance` : 0,1 pour 10 %.
#[command]
async fn load_compare(
    app: App,
    collection_id: String,
    before: String,
    after: String,
    tolerance: f64,
) -> Result<LoadComparison, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        load::compare(&tree, &before, &after, tolerance)
    })
    .await
}

/// Rapport gardé, en `json` ou en `html`.
#[command]
async fn load_export(
    app: App,
    collection_id: String,
    report_id: String,
    format: String,
) -> Result<String, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let lang = Lang::from_settings(&app.state::<Settings>().store.resolve().settings);
        load::export(&tree, &report_id, &format, &Localizer::new(lang))
    })
    .await
}

/// Script k6 d'un brouillon.
#[command]
async fn load_k6(app: App, collection_id: String, draft: JsonValue) -> Result<String, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        load::k6(
            &pipeline(&app, &tree, &collection_id),
            &load::from_draft(&draft.0)?,
        )
    })
    .await
}

/// Rapport d'une exécution terminée : `cli`, `json`, `junit` ou `html`.
#[command]
fn run_report(
    runs: State<'_, Runs>,
    settings: State<'_, Settings>,
    run_id: String,
    format: String,
) -> Result<String, CoreError> {
    let report = runs
        .reports
        .lock()
        .expect("verrou")
        .get(&run_id)
        .cloned()
        .ok_or_else(|| CoreError::new("run-unknown").arg("id", run_id))?;
    let lang = Lang::from_settings(&settings.store.resolve().settings);
    uf_core::runner::format_report(&report, &format, &Localizer::new(lang))
}

/// Choisit un fichier de données (CSV ou JSON) et le lit pour le runner.
#[command]
async fn run_pick_data(app: App) -> Result<Option<RunData>, CoreError> {
    blocking(move || {
        let Some(path) = app.host().pick_file("CSV, JSON", &["csv", "json"]) else {
            return Ok(None);
        };
        let text = std::fs::read_to_string(&path).map_err(|e| {
            CoreError::new("io")
                .arg("path", path.display().to_string())
                .arg("message", e.to_string())
        })?;
        let format = match path.extension().and_then(|e| e.to_str()) {
            Some("json") => "json",
            _ => "csv",
        };
        Ok(Some(RunData {
            format: format.to_owned(),
            name: path
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_default(),
            text,
        }))
    })
    .await
}

/// Démarre une session de watch : rend son identifiant aussitôt, les
/// événements arrivent par `on_event` (plan 40).
#[command]
async fn watch_start(
    app: App,
    collection_id: String,
    run: uf_core::watch_run::WatchRun,
    on_event: Channel<uf_core::watch_run::WatchEvent>,
) -> Result<String, CoreError> {
    let (tree, _) = {
        let app = app.clone();
        let id = collection_id.clone();
        blocking(move || open_tree(&app, &id, None)).await?
    };
    // Échoue tout de suite (déclencheur, cible, chemins) plutôt que dans le fil.
    {
        let pipeline = pipeline(&app, &tree, &collection_id);
        uf_core::watch_run::check(&pipeline, &run)?;
    }
    let watch_id = uf_core::collections::new_id();
    let cancel = Arc::new(AtomicBool::new(false));
    app.state::<Runs>().watches.lock().expect("verrou").insert(
        watch_id.clone(),
        WatchSession {
            cancel: cancel.clone(),
            thread: None,
        },
    );
    let handle = app.clone();
    let id = watch_id.clone();
    let stopping = cancel.clone();
    let thread = std::thread::spawn(move || {
        let mut pipeline = pipeline(&handle, &tree, &collection_id);
        let engine = handle.clone();
        let stop = stopping.clone();
        pipeline.send = Arc::new(move |request| {
            let engine = &engine.state::<Http>().engine;
            uf_core::send::wait_unless(engine, request, &|| stop.load(Ordering::SeqCst))
        });
        if let Err(error) = uf_core::watch_run::run(&pipeline, &run, stopping, |event| {
            let _ = on_event.send(event);
        }) {
            let _ = on_event.send(uf_core::watch_run::WatchEvent::Failed { error });
        }
        handle
            .state::<Runs>()
            .watches
            .lock()
            .expect("verrou")
            .remove(&id);
    });
    if let Some(session) = app
        .state::<Runs>()
        .watches
        .lock()
        .expect("verrou")
        .get_mut(&watch_id)
    {
        session.thread = Some(thread);
    }
    Ok(watch_id)
}

/// Arrête une session de watch et attend qu'elle ait annulé son exécution en
/// cours et fermé ses watchers (plan 40). Inconnue ou déjà finie : sans effet.
#[command]
async fn watch_stop(app: App, watch_id: String) -> Result<(), CoreError> {
    let session = app
        .state::<Runs>()
        .watches
        .lock()
        .expect("verrou")
        .remove(&watch_id);
    let Some(mut session) = session else {
        return Ok(());
    };
    session.cancel.store(true, Ordering::SeqCst);
    if let Some(thread) = session.thread.take() {
        blocking(move || {
            let _ = thread.join();
            Ok(())
        })
        .await?;
    }
    Ok(())
}

/// Résultats du mode watch pour une cible, du plus récent au plus ancien.
#[command]
async fn watch_history(
    app: App,
    collection_id: String,
    target: uf_core::watch_run::WatchTarget,
    limit: Option<u32>,
) -> Result<Vec<uf_core::watch_run::WatchRecord>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let limit = limit.unwrap_or(uf_core::db::MAX_WATCH_RUNS as u32) as usize;
        uf_core::watch_run::history(&tree, &target, limit)
    })
    .await
}

/// Script converti, et ce qui reste à reprendre à la main.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
struct ScriptConverted {
    code: String,
    notes: Vec<ScriptNote>,
}

#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
struct ScriptNote {
    /// Expression sans équivalent ; vide si le script est illisible.
    expression: String,
    line: u32,
}

/// Traduit un script d'un dialecte à l'autre, à la demande (plan 35).
#[command]
fn script_convert(code: String, from: String, to: String) -> ScriptConverted {
    use uf_core::convert::scripts::{Dialect, convert};
    let dialect = |name: &str| Dialect::parse(Some(name)).unwrap_or(Dialect::Pm);
    let out = convert(&code, dialect(&from), dialect(&to));
    ScriptConverted {
        code: out.code,
        notes: out
            .notes
            .into_iter()
            .map(|note| ScriptNote {
                expression: note.expression,
                line: note.line,
            })
            .collect(),
    }
}

/// Vérifie la syntaxe d'un script sans l'exécuter (éditeur, plan 26).
#[command]
fn script_lint(code: String, dialect: String) -> Vec<uf_core::script::ScriptDiagnostic> {
    uf_core::script::lint(&code, uf_core::script::Dialect::parse(Some(&dialect)))
}

/// Code JavaScript d'une assertion sur une valeur de réponse (plan 27).
#[command]
fn assertion_generate(path: String, kind: String, value: JsonValue) -> Result<String, CoreError> {
    let kind = uf_core::assertion::AssertionKind::parse(&kind)?;
    Ok(uf_core::assertion::generate(&path, kind, Some(&value.0)))
}

/// Fige la réponse `exec_id` en snapshot commité pour la requête `path`.
#[command]
async fn snapshot_save(
    app: App,
    collection_id: String,
    path: String,
    name: String,
    exec_id: u32,
    meta: JsonValue,
    ignore: Vec<String>,
) -> Result<String, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let store = app.state::<Http>().engine.store().clone();
        let Some(len) = store.len(exec_id) else {
            return Err(CoreError::new("response-expired"));
        };
        let body = store
            .read(exec_id, 0, len)
            .and_then(Result::ok)
            .unwrap_or_default();
        let status = meta
            .0
            .get("status")
            .and_then(|value| value.as_u64())
            .unwrap_or(0) as u16;
        let headers = meta
            .0
            .get("headers")
            .and_then(|value| value.as_array())
            .map(|headers| {
                headers
                    .iter()
                    .filter_map(|header| {
                        Some((
                            header.get("name")?.as_str()?.to_owned(),
                            header.get("value")?.as_str()?.to_owned(),
                        ))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        let mut snapshot = uf_core::snapshot::capture_parts(&name, status, headers, &body);
        snapshot.ignore = ignore;
        uf_core::snapshot::save(tree.storage(), &path, &snapshot)
    })
    .await
}

/// SDL du schéma d'une requête GraphQL : son fichier `schema:` s'il est donné,
/// sinon introspection envoyée avec l'URL, les headers et l'auth de la requête
/// (action explicite de l'utilisateur).
#[command]
async fn graphql_schema(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
) -> Result<String, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let item = item_from_json(&path, &request.0)?;
        if let uf_core::Item::Graphql(gql) = &item
            && let Some(schema) = gql.schema.as_deref().filter(|s| !s.trim().is_empty())
        {
            return uf_core::graphql::read_schema(tree.storage(), schema);
        }
        let introspect = uf_core::graphql::introspection_item(&item)?;
        let mut prepared = prepare_send(&app, &tree, &collection_id, &path, &introspect, None)?;
        let answer = pipeline(&app, &tree, &collection_id).exchange(&mut prepared)?;
        uf_core::graphql::schema_from_introspection(&answer.body)
    })
    .await
}

/// Diagnostics GraphQL avant l'envoi : variables `{{…}}` rendues, puis requête et
/// variables vérifiées contre `schema` (SDL) s'il est donné.
#[command]
async fn graphql_validate(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
    schema: Option<String>,
) -> Result<Vec<GraphqlDiagnostic>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let uf_core::Item::Graphql(gql) = item_from_json(&path, &request.0)? else {
            return Err(CoreError::new("graphql-not-graphql"));
        };
        let loaded = load_variables(&app, &tree, &collection_id, &path)?;
        let variables = gql.graphql.variables.unwrap_or_default();
        // Une variable inconnue reste `{{nom}}` : le JSON invalide le signalera.
        let variables = variables::preview_template(&loaded, &variables)
            .map(|preview| preview.text)
            .unwrap_or(variables);
        Ok(uf_core::graphql::validate(
            schema.as_deref(),
            &gql.graphql.query,
            gql.operation_name.as_deref(),
            &variables,
        ))
    })
    .await
}

/// Champs cochés du constructeur visuel ; `null` si le texte est invalide ou vide.
#[command]
async fn graphql_selection(
    query: String,
    operation: Option<String>,
) -> Result<Option<GraphqlSelection>, CoreError> {
    blocking(move || {
        Ok(uf_core::graphql_builder::selection(
            &query,
            operation.as_deref(),
        ))
    })
    .await
}

/// Texte de la requête après une case cochée dans le constructeur visuel.
#[command]
async fn graphql_edit(
    schema: String,
    query: String,
    operation: Option<String>,
    edit: GraphqlEdit,
) -> Result<String, CoreError> {
    blocking(move || {
        uf_core::graphql_builder::Builder::new(&schema)?.edit(&query, operation.as_deref(), &edit)
    })
    .await
}

/// Enregistre un SDL dans `specs/` de la collection ; renvoie son chemin.
#[command]
async fn graphql_save_schema(
    app: App,
    collection_id: String,
    name: String,
    sdl: String,
) -> Result<String, CoreError> {
    tree_edit(app, collection_id, move |tree| {
        uf_core::graphql::save_schema(tree.storage(), &name, &sdl)
    })
    .await
}

/// `data` et `errors` d'une réponse GraphQL (positions et chemins des erreurs).
#[command]
async fn response_graphql(app: App, exec_id: ExecId) -> Result<Option<GraphqlParts>, CoreError> {
    blocking(move || {
        let bytes = response_bytes(app.state::<Http>(), exec_id)?;
        Ok(uf_core::graphql::response_parts(&bytes))
    })
    .await
}

fn soap_item(path: &str, request: &JsonValue) -> Result<SoapRequest, CoreError> {
    match item_from_json(path, &request.0)? {
        uf_core::Item::Soap(soap) => Ok(soap),
        _ => Err(CoreError::new("soap-not-soap")),
    }
}

fn grpc_item(path: &str, request: &JsonValue) -> Result<GrpcRequest, CoreError> {
    match item_from_json(path, &request.0)? {
        uf_core::Item::Grpc(grpc) => Ok(grpc),
        _ => Err(CoreError::new("item-unknown").arg("path", path)),
    }
}

/// Services du `.proto` choisi ou du schéma déjà donné par le serveur ; `null` :
/// inconnus. `reflect` demande le schéma au serveur.
#[command]
async fn grpc_describe(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
    reflect: bool,
) -> Result<Option<Vec<GrpcService>>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let request = grpc_item(&path, &request)?;
        let known = app.state::<Reflected>();
        if reflect {
            uf_core::grpc::reflect(
                &pipeline(&app, &tree, &collection_id),
                &path,
                &request,
                &SendContext::default(),
                known,
            )?;
        }
        uf_core::grpc::describe(tree.storage(), &request, known)
    })
    .await
}

/// Exemple et schéma du message de la méthode choisie.
#[command]
async fn grpc_message(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
) -> Result<Option<GrpcMessage>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let request = grpc_item(&path, &request)?;
        uf_core::grpc::message(tree.storage(), &request, app.state::<Reflected>())
    })
    .await
}

/// Garde dans `protos/` le schéma donné par le serveur ; rend son chemin.
#[command]
async fn grpc_save_schema(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
) -> Result<String, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let request = grpc_item(&path, &request)?;
        uf_core::grpc::save_schema(tree.storage(), &request, app.state::<Reflected>())
    })
    .await
}

/// Services, ports et opérations d'un WSDL de la collection.
#[command]
async fn soap_describe(
    app: App,
    collection_id: String,
    wsdl: String,
) -> Result<SoapDescription, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::soap::describe(tree.storage(), &wsdl)
    })
    .await
}

/// Enveloppe d'exemple de l'opération choisie, avec ou sans ses éléments facultatifs.
#[command]
async fn soap_generate(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
    optional: bool,
) -> Result<String, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::soap::generate(tree.storage(), &soap_item(&path, &request)?, optional)
    })
    .await
}

/// Écarts entre l'enveloppe et le schéma de l'opération.
#[command]
async fn soap_validate(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
) -> Result<Vec<SoapDiagnostic>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::soap::validate(tree.storage(), &soap_item(&path, &request)?)
    })
    .await
}

/// Éléments, attributs et valeurs que l'éditeur propose dans l'enveloppe.
#[command]
async fn soap_hints(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
) -> Result<Vec<SoapHint>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::soap::hints(tree.storage(), &soap_item(&path, &request)?)
    })
    .await
}

/// Réindente un document XML sans toucher à ses balises.
#[command]
fn xml_format(text: String) -> Result<String, CoreError> {
    uf_core::soap::format(&text)
}

/// Fault, arbre et JSON d'une réponse XML ; `null` si elle n'en est pas une.
#[command]
async fn response_xml(app: App, exec_id: ExecId) -> Result<Option<XmlResponse>, CoreError> {
    blocking(move || {
        let bytes = response_bytes(app.state::<Http>(), exec_id)?;
        Ok(uf_core::soap::response_xml(&bytes))
    })
    .await
}

/// Page reçue, complétée de ses images, styles et polices (plan 79). Sans `asked`,
/// seuls les sites choisis dans les paramètres sont chargés ; `null` pour les autres.
#[command]
#[allow(clippy::too_many_arguments)]
async fn response_page(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
    exec_id: ExecId,
    url: String,
    content_type: String,
    asked: bool,
) -> Result<Option<PagePreview>, CoreError> {
    blocking(move || {
        let url = web_page::address(&url)?;
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let settings = &app.state::<Settings>().store;
        let sites = settings
            .resolve()
            .settings
            .response
            .map(|response| response.preview_sites)
            .unwrap_or_default();
        if !asked && !web_page::always(&sites, &url) {
            return Ok(None);
        }
        let body =
            match app
                .state::<Http>()
                .engine
                .store()
                .read(exec_id, 0, web_page::MAX_SIZE as u64)
            {
                Some(Ok(bytes)) => bytes,
                _ => return Err(CoreError::new("response-expired")),
            };
        let item = item_from_json(&path, &request.0)?;
        let effective = tree.effective(&path, &item, settings)?;
        let loaded = load_variables(&app, &tree, &collection_id, &path)?;
        let effective = uf_core::request::render_variables(&effective, &loaded)?;
        let html = web_page::decode(&content_type, &body);
        web_page::load(
            &web_page::Page {
                html: &html,
                url: &url,
            },
            &web_page::requests(&effective, tree.root()),
        )
        .map(Some)
    })
    .await
}

/// Octets, trames, connexion et certificats d'un envoi (plan 49).
#[command]
fn response_inspection(
    http: State<'_, Http>,
    exec_id: ExecId,
) -> Option<uf_core::exec::Inspection> {
    http.engine.inspection(exec_id)
}

/// Interrompt un envoi.
#[command]
fn request_cancel(http: State<'_, Http>, exec_id: ExecId) {
    http.streams.cancel(exec_id);
}

/// Connexion OAuth 2 en cours : une nouvelle annule la précédente.
#[derive(Default)]
struct OAuthLogin(Mutex<Arc<AtomicBool>>);

/// Session OAuth 2 du brouillon `request`, ou de l'auth dont il hérite.
fn oauth_session(
    app: &App,
    collection_id: &str,
    path: &str,
    request: &JsonValue,
) -> Result<Option<Session>, CoreError> {
    let (tree, _) = open_tree(app, collection_id, None)?;
    let item = item_from_json(path, &request.0)?;
    pipeline(app, &tree, collection_id).oauth_session(path, &item)
}

/// Jeton OAuth 2 enregistré pour cette requête.
#[command]
async fn oauth_token_status(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
) -> Result<Option<OAuthTokenInfo>, CoreError> {
    blocking(
        move || match oauth_session(&app, &collection_id, &path, &request)? {
            Some(session) => session.status(app.state::<AppSecrets>().store.as_ref()),
            None => Ok(None),
        },
    )
    .await
}

/// Obtient un jeton par le flux configuré, au besoin dans le navigateur du
/// système. `done` et `failed` : textes de la page affichée au retour.
#[command]
async fn oauth_token_obtain(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
    done: String,
    failed: String,
    on_progress: Channel<OAuthProgress>,
) -> Result<OAuthTokenInfo, CoreError> {
    blocking(move || {
        let session = oauth_session(&app, &collection_id, &path, &request)?
            .ok_or_else(|| CoreError::new("oauth-token-fixed"))?;
        let cancel = Arc::new(AtomicBool::new(false));
        std::mem::replace(
            &mut *app.state::<OAuthLogin>().0.lock().expect("verrou"),
            cancel.clone(),
        )
        .store(true, Ordering::Relaxed);
        let visit = |url: &str| app.host().sign_in(url);
        session.obtain(
            app.state::<AppSecrets>().store.as_ref(),
            &Interaction {
                open: &|url| {
                    app.host()
                        .open_url(url)
                        .map_err(|error| CoreError::new("oauth-browser").arg("message", error))
                },
                progress: &|step| {
                    let _ = on_progress.send(step);
                },
                cancel: &cancel,
                page: CallbackPage { done, failed },
                redirect: app
                    .host()
                    .sign_in_address()
                    .map(|uri| Redirect { uri, visit: &visit }),
            },
        )
    })
    .await
}

/// Abandonne la connexion OAuth 2 en cours.
#[command]
fn oauth_token_cancel(login: State<'_, OAuthLogin>) {
    login
        .0
        .lock()
        .expect("verrou")
        .store(true, Ordering::Relaxed);
}

/// Révoque un jeton enregistré auprès du serveur, puis l'oublie.
#[command]
async fn oauth_token_revoke(app: App, collection_id: String, key: String) -> Result<(), CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        pipeline(&app, &tree, &collection_id)
            .oauth_session_of(&key)?
            .ok_or_else(|| CoreError::new("oauth-token-orphan"))?
            .revoke(app.state::<AppSecrets>().store.as_ref())
    })
    .await
}

/// Jetons OAuth 2 enregistrés d'une collection, sans leur valeur.
#[command]
async fn oauth_tokens_list(
    app: App,
    collection_id: String,
) -> Result<Vec<OAuthTokenInfo>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::oauth::list(
            &tree,
            app.state::<AppSecrets>().store.as_ref(),
            &collection_id,
        )
    })
    .await
}

/// Oublie un jeton enregistré, sans prévenir le serveur.
#[command]
async fn oauth_token_delete(
    app: App,
    collection_id: String,
    key: String,
) -> Result<bool, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::oauth::delete(&tree, &collection_id, &key)
    })
    .await
}

/// Options de « Copier comme… » (plan 23).
#[derive(Debug, Clone, Default, serde::Deserialize, specta::Type)]
#[serde(rename_all = "camelCase")]
struct CodegenOptions {
    /// Espaces par niveau d'indentation (2 par défaut).
    indent: Option<u8>,
    /// "resolved" (défaut) ou "placeholders" pour laisser les variables.
    variables: Option<String>,
}

/// Générateur de code ; ceux d'u-fetch ont une traduction, ceux des plugins un
/// libellé.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
struct CodegenGenerator {
    code: String,
    label: Option<String>,
}

/// Générateurs de code disponibles pour ce fichier, dans l'ordre du registre.
#[command]
async fn codegen_generators(
    app: App,
    collection_id: String,
    path: String,
) -> Result<Vec<CodegenGenerator>, CoreError> {
    use uf_core::convert::codegen;
    let ours = |code: &str| CodegenGenerator {
        code: code.to_owned(),
        label: None,
    };
    let kind = path.trim_end_matches(".yaml").rsplit('.').next();
    let live = codegen::live::ids(kind.unwrap_or_default());
    if !live.is_empty() {
        return Ok(live.iter().map(|id| ours(id)).collect());
    }
    let soap = kind == Some("soap");
    let mut all: Vec<CodegenGenerator> = codegen::ids()
        .into_iter()
        .filter(|(id, _)| soap || !id.starts_with("soap-"))
        .map(|(id, _)| ours(id))
        .collect();
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let collection = uf_core::plugins::of_collection(tree.storage());
        let plugins = uf_core::plugins::current().generators(&collection);
        all.extend(plugins.into_iter().map(|choice| CodegenGenerator {
            code: choice.code,
            label: Some(choice.label),
        }));
        Ok(all)
    })
    .await
}

/// Génère du code pour la requête résolue (ou avec ses variables laissées).
#[command]
async fn codegen(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
    generator: String,
    codegen_options: Option<CodegenOptions>,
) -> Result<String, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let item = item_from_json(&path, &request.0)?;
        let effective = {
            let settings = &app.state::<Settings>().store;
            tree.effective(&path, &item, settings)?
        };
        let loaded = load_variables(&app, &tree, &collection_id, &path)?;
        let ipc = codegen_options.unwrap_or_default();
        let keep_variables = ipc.variables.as_deref() == Some("placeholders");
        let options = uf_core::convert::codegen::CodegenOptions {
            secrets: uf_core::variables::secret_entries(&loaded),
            indent: ipc.indent.unwrap_or(2).max(1) as usize,
            keep_variables,
        };
        let request = if keep_variables {
            uf_core::request::codegen_request_unrendered(&effective, tree.root())?
        } else {
            let rendered = uf_core::request::render_variables(&effective, &loaded)?;
            let rendered = uf_core::oauth::with_placeholder(rendered);
            let resolved = uf_core::request::resolve(&rendered, tree.root())?;
            uf_core::request::codegen_request(&resolved)
        };
        let rendering = (!keep_variables).then_some(&loaded);
        match uf_core::realtime::codegen(&item, request.clone(), rendering)? {
            Some(live) => uf_core::convert::codegen::live::generate(&generator, &live, &options),
            None => {
                let collection = uf_core::plugins::of_collection(tree.storage());
                uf_core::plugins::generate(&generator, &request, &options, &collection)
            }
        }
    })
    .await
}
/// Auth effective (héritage résolu) et sa provenance pour l'onglet Auth.
#[command]
async fn request_auth(
    app: App,
    collection_id: String,
    path: String,
    request: JsonValue,
) -> Result<EffectiveAuth, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let item = item_from_json(&path, &request.0)?;
        let settings = &app.state::<Settings>().store;
        uf_core::request::effective_auth(tree.storage(), tree.root(), &path, &item, settings)
    })
    .await
}

fn response_bytes(http: &Http, exec_id: ExecId) -> Result<Vec<u8>, CoreError> {
    let store = http.engine.store();
    let len = store
        .len(exec_id)
        .ok_or_else(|| CoreError::new("response-expired"))?;
    match store.read(exec_id, 0, len) {
        Some(Ok(bytes)) => Ok(bytes),
        _ => Err(CoreError::new("response-expired")),
    }
}

/// Body d'une réponse, lu par blocs.
fn response_reader(http: &Http, exec_id: ExecId) -> Result<BodyReader<'_>, CoreError> {
    let store = http.engine.store();
    if store.len(exec_id).is_none() {
        return Err(CoreError::new("response-expired"));
    }
    Ok(BodyReader::new(store, exec_id))
}

/// Premiers résultats d'un filtre JSONPath sur le body d'une réponse (plan 17).
#[command]
async fn response_jsonpath(
    app: App,
    exec_id: ExecId,
    expression: String,
) -> Result<Matches, CoreError> {
    blocking(move || {
        let body = response_reader(app.state::<Http>(), exec_id)?;
        uf_core::response::first_matches(body, &expression, 1_000)
    })
    .await
}

/// Schéma JSON déduit d'une réponse, pour l'attente `expect.schema` (plan 54).
#[command]
async fn response_schema(app: App, exec_id: ExecId) -> Result<JsonValue, CoreError> {
    blocking(move || {
        let bytes = response_bytes(app.state::<Http>(), exec_id)?;
        uf_core::response::schema(&bytes)
    })
    .await
}

/// Page du tableau JSON d'une réponse (racine ou chemin JSONPath).
#[command]
async fn response_table(
    app: App,
    exec_id: ExecId,
    path: Option<String>,
    offset: f64,
    limit: f64,
) -> Result<TablePage, CoreError> {
    blocking(move || {
        let body = response_reader(app.state::<Http>(), exec_id)?;
        uf_core::response::table_page(body, path.as_deref(), offset, limit)
    })
    .await
}

/// Nombre de lignes et taille d'une vue par lignes.
#[derive(serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
struct LinesInfo {
    /// Nom de la vue, pour en lire les lignes.
    view: String,
    lines: f64,
    bytes: f64,
}

/// Prépare la vue par lignes d'un body, mis en forme ou tel que reçu ; les lignes se
/// lisent ensuite par `uf://localhost/lines/{id}?start=&count=&view=`.
#[command]
async fn response_lines(
    app: App,
    exec_id: ExecId,
    format: Option<BodyFormat>,
) -> Result<LinesInfo, CoreError> {
    blocking(move || {
        let http = app.state::<Http>();
        let store = http.engine.store();
        let (view, index) = http
            .views
            .open(exec_id, format, BodyReader::new(store, exec_id))
            .map_err(|error| {
                if error.kind() == std::io::ErrorKind::NotFound {
                    CoreError::new("response-expired")
                } else {
                    CoreError::new("io")
                        .arg("path", "body")
                        .arg("message", error.to_string())
                }
            })?;
        Ok(LinesInfo {
            view,
            lines: index.lines() as f64,
            bytes: index.bytes() as f64,
        })
    })
    .await
}

/// Body mis en forme, en entier.
#[command]
async fn response_formatted(
    app: App,
    exec_id: ExecId,
    format: BodyFormat,
) -> Result<String, CoreError> {
    blocking(move || {
        let mut out = Vec::new();
        format
            .write(response_reader(app.state::<Http>(), exec_id)?, &mut out)
            .map_err(|_| CoreError::new("response-expired"))?;
        Ok(String::from_utf8_lossy(&out).into_owned())
    })
    .await
}

/// Enregistre le body d'une réponse, tel que reçu ou mis en forme, dans un fichier
/// choisi par l'utilisateur.
#[command]
async fn response_save(
    app: App,
    exec_id: ExecId,
    name: String,
    format: Option<BodyFormat>,
) -> Result<bool, CoreError> {
    blocking(move || {
        let http = app.state::<Http>();
        let saved = app.host().save_file(&name, &mut |path| {
            let io_error = |e: std::io::Error| {
                CoreError::new("io")
                    .arg("path", path.display().to_string())
                    .arg("message", e.to_string())
            };
            let mut reader = BodyReader::new(http.engine.store(), exec_id);
            let mut file = std::fs::File::create(path).map_err(io_error)?;
            match format {
                Some(format) => format.write(reader, file),
                None => std::io::copy(&mut reader, &mut file).map(drop),
            }
            .map_err(io_error)
        })?;
        Ok(saved.is_some())
    })
    .await
}

fn local_history_db(tree: &Tree) -> Result<LocalDb, CoreError> {
    LocalDb::open(&tree.root().join(".ufetch").join("local.db"))
}

/// Recherche dans l'historique de la collection (FTS5 + filtres).
#[command]
async fn history_query(
    app: App,
    collection_id: String,
    query: HistoryQuery,
) -> Result<Vec<HistoryRow>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let db = local_history_db(&tree)?;
        let mut query = query;
        if query.collection.is_none() {
            query.collection = Some(collection_id);
        }
        uf_core::history::query(&db, &query)
    })
    .await
}

/// Détail décodé d'une entrée d'historique.
#[command]
async fn history_get(
    app: App,
    collection_id: String,
    id: f64,
) -> Result<Option<HistoryDetail>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let db = local_history_db(&tree)?;
        uf_core::history::get(&db, id)
    })
    .await
}

/// Vide l'historique de la collection.
#[command]
async fn history_clear(app: App, collection_id: String) -> Result<f64, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let db = local_history_db(&tree)?;
        Ok(uf_core::history::clear(&db)? as f64)
    })
    .await
}

/// Rejoue une entrée : `exact` renvoie la requête résolue enregistrée ;
/// `currentEnvironment` réévalue la requête source avec l'environnement courant.
/// Le rejeu est lui-même ajouté à l'historique.
#[command]
async fn history_replay(
    app: App,
    collection_id: String,
    id: f64,
    mode: String,
    on_event: Channel<ExecEvent>,
) -> Result<ExecId, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let db = local_history_db(&tree)?;
        let item_id = uf_core::history::source_item(&db, id).unwrap_or_default();
        let prepared = match mode.as_str() {
            "exact" => Prepared {
                resolved: uf_core::history::replay_exact(&db, id)?,
                tail: Tail {
                    cookies_enabled: false,
                    ..Tail::default()
                },
                skip: false,
                next_request: None,
                outputs: Vec::new(),
                oauth: None,
            },
            "currentEnvironment" => {
                let path = tree
                    .path_of_id(&uf_core::history::source_item(&db, id)?)
                    .ok_or_else(|| CoreError::new("history-no-source").arg("id", id.to_string()))?;
                let item = tree.read_request(&path)?;
                prepare_send(&app, &tree, &collection_id, &path, &item, None)?
            }
            _ => return Err(CoreError::new("history-replay-mode").arg("mode", mode)),
        };
        Ok(dispatch(
            &app,
            &tree,
            collection_id,
            item_id,
            prepared,
            None,
            on_event,
        ))
    })
    .await
}

/// Enregistre une entrée comme nouvelle requête `.req.yaml` sous `parent`
/// (valeurs résolues) ; renvoie son chemin.
#[command]
async fn history_save(
    app: App,
    collection_id: String,
    id: f64,
    parent: Option<String>,
    name: String,
) -> Result<String, CoreError> {
    tree_edit(app, collection_id, move |tree| {
        let db = local_history_db(tree)?;
        uf_core::history::save_to_collection(&db, tree, id, parent.as_deref(), &name)
    })
    .await
}

/// Diff texte entre deux entrées (réponses), pour la comparaison.
#[command]
async fn history_diff(
    app: App,
    collection_id: String,
    a: f64,
    b: f64,
) -> Result<String, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let db = local_history_db(&tree)?;
        let left = uf_core::history::get(&db, a)?;
        let right = uf_core::history::get(&db, b)?;
        Ok(uf_core::history::diff(
            &left
                .and_then(|entry| entry.response_body)
                .unwrap_or_default(),
            &right
                .and_then(|entry| entry.response_body)
                .unwrap_or_default(),
        ))
    })
    .await
}
/// Corps d'une réponse désignée par [`ResponseRef`].
fn response_for_diff(app: &App, tree: &Tree, source: &ResponseRef) -> Result<Vec<u8>, CoreError> {
    match source {
        ResponseRef::Live { exec_id } => response_bytes(app.state::<Http>(), *exec_id),
        ResponseRef::History { id } => {
            let db = local_history_db(tree)?;
            let detail = uf_core::history::get(&db, *id)?
                .ok_or_else(|| CoreError::new("history-unknown").arg("id", id.to_string()))?;
            detail
                .response_body
                .map(String::into_bytes)
                .ok_or_else(|| CoreError::new("response-diff-no-body").arg("id", id.to_string()))
        }
        ResponseRef::Text { body } => Ok(body.clone().into_bytes()),
    }
}

/// Diff sémantique de deux réponses (plan 39) ; chaque changement part par le canal.
#[command]
async fn response_diff(
    app: App,
    collection_id: String,
    a: ResponseRef,
    b: ResponseRef,
    ignores: Vec<String>,
    by_id: bool,
    on_change: Channel<Change>,
) -> Result<DiffSummary, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let left = response_for_diff(&app, &tree, &a)?;
        let right = response_for_diff(&app, &tree, &b)?;
        let options = uf_core::response::diff::DiffOptions { ignores, by_id };
        let mut count = 0u32;
        let mut emit = |change: Change| {
            count += 1;
            let _ = on_change.send(change);
        };
        let format = uf_core::response::diff::stream(&left, &right, &options, &mut emit)?;
        Ok(DiffSummary {
            format,
            changes: count,
        })
    })
    .await
}

/// Chemins ignorés mémorisés pour la requête `item_id`.
#[command]
async fn response_diff_ignores(
    app: App,
    collection_id: String,
    item_id: String,
) -> Result<Vec<String>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        local_history_db(&tree)?.response_diff_ignores(&item_id)
    })
    .await
}

/// Ajoute un chemin ignoré à la requête `item_id` et rend la liste à jour.
#[command]
async fn response_diff_ignore_add(
    app: App,
    collection_id: String,
    item_id: String,
    path: String,
) -> Result<Vec<String>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let db = local_history_db(&tree)?;
        db.response_diff_ignore_add(&item_id, &path)?;
        db.response_diff_ignores(&item_id)
    })
    .await
}

/// Retire un chemin ignoré à la requête `item_id` et rend la liste à jour.
#[command]
async fn response_diff_ignore_remove(
    app: App,
    collection_id: String,
    item_id: String,
    path: String,
) -> Result<Vec<String>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let db = local_history_db(&tree)?;
        db.response_diff_ignore_remove(&item_id, &path)?;
        db.response_diff_ignores(&item_id)
    })
    .await
}

/// Remplace toute la liste des chemins ignorés de la requête `item_id`.
#[command]
async fn response_diff_ignores_set(
    app: App,
    collection_id: String,
    item_id: String,
    paths: Vec<String>,
) -> Result<Vec<String>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let db = local_history_db(&tree)?;
        db.response_diff_ignores_set(&item_id, &paths)?;
        db.response_diff_ignores(&item_id)
    })
    .await
}

/// Événement d'un envoi de la matrice : l'environnement et son rang accompagnent
/// l'événement du moteur (l'`ExecId` est rendu par la commande).
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
struct MatrixEvent {
    env_id: String,
    index: u32,
    event: ExecEvent,
}

/// Envoie la requête `request_id` sur chaque environnement en même temps (multi
/// curl) ; rend les `ExecId` dans l'ordre de `env_ids`.
#[command]
async fn matrix_send(
    app: App,
    collection_id: String,
    request_id: String,
    env_ids: Vec<String>,
    on_event: Channel<MatrixEvent>,
) -> Result<Vec<ExecId>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let path = tree
            .path_of_id(&request_id)
            .ok_or_else(|| CoreError::new("item-unknown").arg("path", request_id.clone()))?;
        let item = tree.read_request(&path)?;
        let (item_id, _) = uf_core::runner::identity(&item);
        let prepared = {
            let pipeline = pipeline(&app, &tree, &collection_id);
            uf_core::matrix::prepare_all(&pipeline, &path, &item, &env_ids)?
        };
        let mut ids = Vec::with_capacity(prepared.len());
        for (index, (env_id, prepared)) in env_ids.into_iter().zip(prepared).enumerate() {
            let channel = on_event.clone();
            ids.push(dispatch_to(
                &app,
                &tree,
                collection_id.clone(),
                item_id.clone(),
                prepared,
                None,
                move |event| {
                    let _ = channel.send(MatrixEvent {
                        env_id: env_id.clone(),
                        index: index as u32,
                        event,
                    });
                },
            ));
        }
        Ok(ids)
    })
    .await
}

/// Cookies de la collection, filtrés par domaine si demandé.
#[command]
async fn cookies_list(
    app: App,
    collection_id: String,
    domain: Option<String>,
) -> Result<Vec<CookieView>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let db = local_history_db(&tree)?;
        let jar = db
            .cookies_load()?
            .map(|json| CookieJar::from_json(&json))
            .unwrap_or_default();
        Ok(jar.list(domain.as_deref()))
    })
    .await
}

/// Ajoute ou remplace un cookie puis persiste le jar.
#[command]
async fn cookie_set(
    app: App,
    collection_id: String,
    cookie: CookieDraft,
) -> Result<Vec<CookieView>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let db = local_history_db(&tree)?;
        let mut jar = db
            .cookies_load()?
            .map(|json| CookieJar::from_json(&json))
            .unwrap_or_default();
        jar.set(&cookie)?;
        db.cookies_save(&jar.to_json()?)?;
        Ok(jar.list(None))
    })
    .await
}

/// Supprime un cookie par domaine, chemin et nom.
#[command]
async fn cookie_delete(
    app: App,
    collection_id: String,
    domain: String,
    path: String,
    name: String,
) -> Result<Vec<CookieView>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let db = local_history_db(&tree)?;
        let mut jar = db
            .cookies_load()?
            .map(|json| CookieJar::from_json(&json))
            .unwrap_or_default();
        jar.delete(&domain, &path, &name);
        db.cookies_save(&jar.to_json()?)?;
        Ok(jar.list(None))
    })
    .await
}

/// Vide tous les cookies ou seulement un domaine.
#[command]
async fn cookies_clear(
    app: App,
    collection_id: String,
    domain: Option<String>,
) -> Result<Vec<CookieView>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let db = local_history_db(&tree)?;
        let mut jar = db
            .cookies_load()?
            .map(|json| CookieJar::from_json(&json))
            .unwrap_or_default();
        jar.clear(domain.as_deref());
        db.cookies_save(&jar.to_json()?)?;
        Ok(jar.list(None))
    })
    .await
}

/// Importe un jar Netscape.
#[command]
async fn cookies_import(
    app: App,
    collection_id: String,
    text: String,
) -> Result<Vec<CookieView>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let db = local_history_db(&tree)?;
        let mut jar = db
            .cookies_load()?
            .map(|json| CookieJar::from_json(&json))
            .unwrap_or_default();
        jar.import_netscape(&text);
        db.cookies_save(&jar.to_json()?)?;
        Ok(jar.list(None))
    })
    .await
}

/// Exporte le jar au format Netscape.
#[command]
async fn cookies_export(app: App, collection_id: String) -> Result<String, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let db = local_history_db(&tree)?;
        let jar = db
            .cookies_load()?
            .map(|json| CookieJar::from_json(&json))
            .unwrap_or_default();
        Ok(jar.export_netscape())
    })
    .await
}
/// Aperçu local du dépôt git de la collection (aucun réseau).
#[command]
async fn git_overview(app: App, collection_id: String) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

/// Fichiers modifiés du dépôt de la collection.
#[command]
async fn git_status(app: App, collection_id: String) -> Result<Vec<FileStatus>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::status(tree.root())
    })
    .await
}

/// Derniers commits (limite par défaut 50).
#[command]
async fn git_log(
    app: App,
    collection_id: String,
    limit: Option<u32>,
) -> Result<Vec<CommitRow>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::log(tree.root(), limit.unwrap_or(50))
    })
    .await
}

/// Page de l'historique avec son graphe (lanes calculées dans le cœur).
#[command]
async fn git_graph(
    app: App,
    collection_id: String,
    skip: u32,
    limit: u32,
) -> Result<GraphPage, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::graph_page(tree.root(), skip, limit)
    })
    .await
}

/// Fichiers et patchs d'un commit.
#[command]
async fn git_commit_diff(
    app: App,
    collection_id: String,
    id: String,
) -> Result<Vec<ItemDiff>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::commit_diff(tree.root(), &id)
    })
    .await
}

/// Branches locales et leur suivi.
#[command]
async fn git_branches(app: App, collection_id: String) -> Result<Vec<BranchRow>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::branches(tree.root())
    })
    .await
}
/// Stage des chemins puis renvoie l'aperçu git.
#[command]
async fn git_stage(
    app: App,
    collection_id: String,
    paths: Vec<String>,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::stage(tree.root(), &paths)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_unstage(
    app: App,
    collection_id: String,
    paths: Vec<String>,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::unstage(tree.root(), &paths)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_discard(
    app: App,
    collection_id: String,
    paths: Vec<String>,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::discard(tree.root(), &paths)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_commit(
    app: App,
    collection_id: String,
    message: String,
    amend: bool,
    sign_off: bool,
) -> Result<GitOverview, CoreError> {
    let scan_before_commit = app
        .state::<Settings>()
        .store
        .resolve()
        .settings
        .git
        .and_then(|git| git.scan_before_commit)
        .unwrap_or(true);
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        // Le contrôle reçoit les fichiers indexés et bloque le commit si le
        // réglage git.scanBeforeCommit est actif et qu'un secret est trouvé.
        // La signature d'un commit peut demander la passphrase d'une clé.
        with_questions(&app, || {
            uf_core::git::commit_checked(tree.root(), &message, amend, sign_off, |_| {
                if scan_before_commit {
                    let report = uf_core::secret_scan::scan_staged(tree.root(), tree.storage())?;
                    if !report.findings.is_empty() {
                        return Err(CoreError::new("git-secret-scan")
                            .arg("count", report.findings.len() as u32));
                    }
                }
                Ok(())
            })
        })?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_switch(
    app: App,
    collection_id: String,
    name: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::switch(tree.root(), &name)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_branch_create(
    app: App,
    collection_id: String,
    name: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::branch_create(tree.root(), &name)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_branch_delete(
    app: App,
    collection_id: String,
    name: String,
    force: bool,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::branch_delete(tree.root(), &name, force)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_merge(
    app: App,
    collection_id: String,
    name: String,
    no_ff: bool,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::operate(tree.root(), || {
            uf_core::git::merge(tree.root(), &name, no_ff)
        })?;
        uf_core::git::overview(tree.root())
    })
    .await
}

/// `quiet` : fetch de fond, qui échoue plutôt que de poser une question.
#[command]
async fn git_fetch(
    app: App,
    collection_id: String,
    remote: Option<String>,
    prune: bool,
    quiet: bool,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let fetch = || uf_core::git::fetch_prune(tree.root(), remote.as_deref(), prune);
        if quiet {
            fetch()
        } else {
            with_questions(&app, fetch)
        }?;
        uf_core::git::overview(tree.root())
    })
    .await
}

/// Pull, par fusion ou par rebase selon `git.pullMode`.
#[command]
async fn git_pull(
    app: App,
    collection_id: String,
    remote: Option<String>,
) -> Result<GitOverview, CoreError> {
    let settings = app.state::<Settings>().store.resolve().settings;
    let rebase = settings.git.and_then(|git| git.pull_mode) == Some(PullMode::Rebase);
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::operate(tree.root(), || {
            with_questions(&app, || {
                uf_core::git::pull(tree.root(), rebase, remote.as_deref()).map(drop)
            })
        })?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_push(
    app: App,
    collection_id: String,
    remote: Option<String>,
    set_upstream: bool,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        with_questions(&app, || {
            uf_core::git::push(tree.root(), remote.as_deref(), set_upstream)
        })?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_stash_push(
    app: App,
    collection_id: String,
    message: Option<String>,
    untracked: bool,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::stash_push_with(tree.root(), message.as_deref(), untracked)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_stash_pop(
    app: App,
    collection_id: String,
    index: u32,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::stash_pop_index(tree.root(), index)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_stash_drop(
    app: App,
    collection_id: String,
    index: u32,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::stash_drop_at(tree.root(), index)?;
        uf_core::git::overview(tree.root())
    })
    .await
}
/// Changements entre deux branches ou commits ; sans `to`, jusqu'à la copie de travail.
#[command]
async fn git_compare(
    app: App,
    collection_id: String,
    from: String,
    to: Option<String>,
) -> Result<Vec<ItemDiff>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::compare(tree.root(), &from, to.as_deref())
    })
    .await
}

/// Fichiers en conflit, champ par champ.
#[command]
async fn git_conflicts(app: App, collection_id: String) -> Result<Vec<ConflictFile>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::conflicts(tree.root())
    })
    .await
}

/// Résout un fichier en conflit.
#[command]
async fn git_resolve(
    app: App,
    collection_id: String,
    path: String,
    resolution: Resolution,
) -> Result<(), CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::resolve(tree.root(), &path, &resolution)
    })
    .await
}

/// Poursuit le merge, le rebase ou le cherry-pick.
#[command]
async fn git_continue(app: App, collection_id: String) -> Result<(), CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::proceed(tree.root())
    })
    .await
}

/// Abandonne l'opération en cours.
#[command]
async fn git_abort(app: App, collection_id: String) -> Result<(), CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::abort(tree.root())
    })
    .await
}

/// Vrai si le driver de merge est déclaré dans le dépôt.
#[command]
async fn git_driver_installed(app: App, collection_id: String) -> Result<bool, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        Ok(uf_core::git_semantic::driver_installed(tree.root()))
    })
    .await
}

/// Déclare le driver de merge dans le dépôt.
#[command]
async fn git_driver_install(app: App, collection_id: String) -> Result<(), CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::install_driver(tree.root())
    })
    .await
}

/// Scanne les secrets de la collection, ou seulement de son index git.
#[command]
async fn secret_scan(
    app: App,
    collection_id: String,
    staged: bool,
) -> Result<ScanReport, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        if staged {
            uf_core::secret_scan::scan_staged(tree.root(), tree.storage())
        } else {
            uf_core::secret_scan::scan_collection(tree.storage())
        }
    })
    .await
}

/// Ajoute ou retire une empreinte de `ufetch.yaml > secretScan.allow`.
#[command]
async fn secret_scan_allow(
    app: App,
    collection_id: String,
    fingerprint: String,
    allow: bool,
) -> Result<Vec<String>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::secret_scan::set_allowed(tree.storage(), &fingerprint, allow)
    })
    .await
}

/// Convertit une détection en variable secrète : valeur au trousseau, `{{nom}}`
/// dans le fichier, variable `secret: true` dans l'environnement choisi.
#[command]
async fn secret_convert(
    app: App,
    collection_id: String,
    finding: Finding,
    environment: String,
    name: Option<String>,
) -> Result<Converted, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let secrets = app.state::<AppSecrets>();
        uf_core::secret_scan::convert_to_secret(
            tree.storage(),
            secrets.store.as_ref(),
            &collection_id,
            &environment,
            &finding,
            name.as_deref(),
        )
    })
    .await
}

// ------------------------------------------------------ gestionnaire git avancé (plan 37)

/// Diff d'un fichier, découpé en blocs et lignes sélectionnables.
#[command]
async fn git_file_diff(
    app: App,
    collection_id: String,
    path: String,
    staged: bool,
) -> Result<FilePatch, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::file_patch(tree.root(), &path, staged)
    })
    .await
}

/// Indexe exactement les lignes choisies d'un fichier (patch partiel + git apply --cached).
#[command]
async fn git_stage_lines(
    app: App,
    collection_id: String,
    path: String,
    lines: Vec<u32>,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::stage_lines(tree.root(), &path, &lines)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

/// Bascule sur un commit en HEAD détaché.
#[command]
async fn git_checkout(
    app: App,
    collection_id: String,
    commit: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::checkout_detached(tree.root(), &commit)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

/// Crée une branche à partir d'un commit et s'y place.
#[command]
async fn git_branch_at(
    app: App,
    collection_id: String,
    name: String,
    commit: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::branch_create_at(tree.root(), &name, &commit)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

/// Cherry-pick d'un commit, avec résolution sémantique des conflits.
#[command]
async fn git_cherry_pick(
    app: App,
    collection_id: String,
    commit: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::operate(tree.root(), || {
            uf_core::git::cherry_pick(tree.root(), &commit)
        })?;
        uf_core::git::overview(tree.root())
    })
    .await
}

/// Revert d'un commit, avec résolution sémantique des conflits.
#[command]
async fn git_revert(
    app: App,
    collection_id: String,
    commit: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::operate(tree.root(), || uf_core::git::revert(tree.root(), &commit))?;
        uf_core::git::overview(tree.root())
    })
    .await
}

/// Reset soft, mixed ou hard.
#[command]
async fn git_reset(
    app: App,
    collection_id: String,
    commit: String,
    mode: ResetMode,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::reset(tree.root(), &commit, mode)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

/// Aperçu de ce que ferait un reset : fichiers, lignes, commits.
#[command]
async fn git_reset_preview(
    app: App,
    collection_id: String,
    commit: String,
) -> Result<RestorePreview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::reset_preview(tree.root(), &commit)
    })
    .await
}

/// Reflog de HEAD, du plus récent au plus ancien.
#[command]
async fn git_reflog(
    app: App,
    collection_id: String,
    limit: u32,
) -> Result<Vec<ReflogEntry>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::reflog(tree.root(), limit)
    })
    .await
}

/// Aperçu de l'annulation de la dernière opération.
#[command]
async fn git_undo_preview(app: App, collection_id: String) -> Result<RestorePreview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::undo_preview(tree.root())
    })
    .await
}

/// Annule la dernière opération par git reset --keep.
#[command]
async fn git_undo(app: App, collection_id: String) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::undo(tree.root())?;
        uf_core::git::overview(tree.root())
    })
    .await
}

/// Aperçu de la restauration d'une entrée du reflog.
#[command]
async fn git_reflog_preview(
    app: App,
    collection_id: String,
    commit: String,
) -> Result<RestorePreview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::reflog_preview(tree.root(), &commit)
    })
    .await
}

/// Restaure une entrée du reflog par git reset --keep.
#[command]
async fn git_reflog_restore(
    app: App,
    collection_id: String,
    commit: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::reflog_restore(tree.root(), &commit)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

/// Tags locaux.
#[command]
async fn git_tags(app: App, collection_id: String) -> Result<Vec<TagRow>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::tags(tree.root())
    })
    .await
}

#[command]
async fn git_tag_create(
    app: App,
    collection_id: String,
    name: String,
    message: Option<String>,
    commit: Option<String>,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::tag_create(tree.root(), &name, message.as_deref(), commit.as_deref())?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_tag_delete(
    app: App,
    collection_id: String,
    name: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::tag_delete(tree.root(), &name)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_tag_push(
    app: App,
    collection_id: String,
    remote: Option<String>,
    name: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        with_questions(&app, || {
            uf_core::git::push_tag(tree.root(), remote.as_deref(), &name)
        })?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_tag_delete_remote(
    app: App,
    collection_id: String,
    remote: String,
    name: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        with_questions(&app, || {
            uf_core::git::delete_remote_tag(tree.root(), &remote, &name)
        })?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_branch_rename(
    app: App,
    collection_id: String,
    old: String,
    new_name: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::branch_rename(tree.root(), &old, &new_name)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

/// Ce que perdrait la suppression forcée d'une branche.
#[command]
async fn git_branch_unmerged(
    app: App,
    collection_id: String,
    name: String,
) -> Result<u32, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::branch_unmerged(tree.root(), &name)
    })
    .await
}

#[command]
async fn git_branch_delete_remote(
    app: App,
    collection_id: String,
    remote: String,
    name: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        with_questions(&app, || {
            uf_core::git::branch_delete_remote(tree.root(), &remote, &name)
        })?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_set_upstream(
    app: App,
    collection_id: String,
    branch: String,
    upstream: Option<String>,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::set_upstream(tree.root(), &branch, upstream.as_deref())?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_rebase(
    app: App,
    collection_id: String,
    onto: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::operate(tree.root(), || uf_core::git::rebase(tree.root(), &onto))?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_remote_branches(app: App, collection_id: String) -> Result<Vec<String>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::remote_branches(tree.root())
    })
    .await
}

#[command]
async fn git_remotes(app: App, collection_id: String) -> Result<Vec<RemoteRow>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::remotes(tree.root())
    })
    .await
}

#[command]
async fn git_remote_add(
    app: App,
    collection_id: String,
    name: String,
    url: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::remote_add(tree.root(), &name, &url)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_remote_set(
    app: App,
    collection_id: String,
    name: String,
    url: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::remote_set_url(tree.root(), &name, &url)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_remote_remove(
    app: App,
    collection_id: String,
    name: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::remote_remove(tree.root(), &name)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

/// Seul push forcé exposé : force-with-lease (refuse les commits distants inconnus).
#[command]
async fn git_push_force_with_lease(
    app: App,
    collection_id: String,
    remote: Option<String>,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        with_questions(&app, || {
            uf_core::git::push_force_with_lease(tree.root(), remote.as_deref())
        })?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_stash_list(app: App, collection_id: String) -> Result<Vec<StashRow>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::stash_list(tree.root())
    })
    .await
}

#[command]
async fn git_stash_show(app: App, collection_id: String, index: u32) -> Result<String, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::stash_show(tree.root(), index)
    })
    .await
}

#[command]
async fn git_stash_apply(
    app: App,
    collection_id: String,
    index: u32,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::stash_apply_index(tree.root(), index)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

#[command]
async fn git_read_ignore(app: App, collection_id: String) -> Result<String, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::read_ignore(tree.root())
    })
    .await
}

#[command]
async fn git_write_ignore(
    app: App,
    collection_id: String,
    text: String,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::write_ignore(tree.root(), &text)?;
        uf_core::git::overview(tree.root())
    })
    .await
}

/// Git LFS et sous-modules détectés (signalés, non gérés).
#[command]
async fn git_extras(app: App, collection_id: String) -> Result<RepoExtras, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::extras(tree.root())
    })
    .await
}

fn primary_remote(dir: &Path) -> Option<String> {
    uf_core::git::remote_url(dir).or_else(|| {
        uf_core::git::remotes(dir)
            .ok()
            .and_then(|rows| rows.into_iter().next().map(|row| row.url))
    })
}

/// Lien vers un commit sur la forge (GitHub, GitLab, Gitea, Bitbucket, Azure DevOps).
#[command]
async fn git_commit_url(
    app: App,
    collection_id: String,
    commit: String,
) -> Result<Option<String>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        Ok(primary_remote(tree.root())
            .and_then(|url| uf_core::git::forge_commit_url(&url, &commit)))
    })
    .await
}

/// Lien vers une branche ou un tag sur la forge.
#[command]
async fn git_branch_url(
    app: App,
    collection_id: String,
    branch: String,
) -> Result<Option<String>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        Ok(primary_remote(tree.root())
            .and_then(|url| uf_core::git::forge_branch_url(&url, &branch)))
    })
    .await
}

/// Ouvre une URL http(s) dans le navigateur du système (lien de forge).
#[command]
fn open_external(app: App, url: String) -> Result<(), CoreError> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err(CoreError::new("open-failed").arg("message", "unsupported URL"));
    }
    app.host()
        .open_url(&url)
        .map_err(|error| CoreError::new("open-failed").arg("message", error))
}

/// Versions d'un élément, suivi par son identifiant.
#[command]
async fn item_history(
    app: App,
    collection_id: String,
    path: String,
    limit: u32,
) -> Result<Vec<FileVersion>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::item_history(tree.root(), &path, limit)
    })
    .await
}

/// Un élément dans deux versions ; sans `to`, la seconde est la copie de travail.
#[command]
async fn item_compare(
    app: App,
    collection_id: String,
    path: String,
    from: String,
    to: Option<String>,
) -> Result<ItemComparison, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::item_compare(tree.root(), &path, &from, to.as_deref())
    })
    .await
}

/// Remet la version d'un élément dans la copie de travail.
#[command]
async fn item_restore(
    app: App,
    collection_id: String,
    path: String,
    commit: String,
) -> Result<(), CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::item_restore(tree.root(), &path, &commit)
    })
    .await
}

/// Plan initial d'un rebase interactif : commits de `base..HEAD`, du plus ancien au plus récent.
#[command]
async fn git_rebase_plan(
    app: App,
    collection_id: String,
    base: String,
) -> Result<Vec<TodoItem>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::rebase_plan(tree.root(), &base)
    })
    .await
}

/// Aperçu du résultat d'un rebase interactif, sans l'exécuter.
#[command]
async fn git_rebase_preview(
    app: App,
    collection_id: String,
    base: String,
    todo: Vec<TodoItem>,
) -> Result<RebasePreview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git::rebase_preview(tree.root(), &base, &todo)
    })
    .await
}

/// Exécute le rebase interactif ; un conflit est résolu champ par champ (plan 36).
#[command]
async fn git_rebase_interactive(
    app: App,
    collection_id: String,
    base: String,
    todo: Vec<TodoItem>,
) -> Result<GitOverview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::operate(tree.root(), || {
            uf_core::git::rebase_interactive(tree.root(), &base, &todo)
        })?;
        uf_core::git::overview(tree.root())
    })
    .await
}

/// Historique d'un champ d'un élément, suivi par son identifiant (blame sémantique).
#[command]
async fn field_blame(
    app: App,
    collection_id: String,
    item_id: String,
    path: String,
) -> Result<Vec<FieldVersion>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::git_semantic::field_blame(tree.root(), &item_id, &path)
    })
    .await
}

/// Moteur HTTP de l'application.
struct Http {
    engine: Arc<HttpEngine>,
    /// Envois affichés en flux, avec renvoi après un jeton OAuth 2 refusé.
    streams: Streams,
    /// Vues par lignes des gros bodies (visualiseur virtuel, plan 17).
    views: uf_core::body::LineViews,
    /// Envois interrompus dont la suite peut être demandée (plan 82).
    unfinished: Mutex<HashMap<ExecId, Unfinished>>,
    stopped: std::sync::Condvar,
}

/// Trousseau des secrets personnels (plan 15).
struct AppSecrets {
    store: Arc<dyn SecretStore>,
}

/// Charge les variables applicables à `path` (globales, collection, environnement, CI).
fn load_variables(
    app: &App,
    tree: &Tree,
    collection_id: &str,
    path: &str,
) -> Result<variables::LoadedVariables, CoreError> {
    let globals = app.state::<CollectionsState>().collections.globals()?;
    let extra = variables::ci_from_env().into_iter().collect();
    let secrets = app.state::<AppSecrets>();
    variables::load_variables(
        tree.storage(),
        path,
        &globals,
        secrets.store.as_ref(),
        collection_id,
        extra,
    )
}

fn environments_state(
    app: &App,
    collection_id: &str,
    tree: &Tree,
) -> Result<EnvironmentsState, CoreError> {
    let globals = app.state::<CollectionsState>().collections.globals()?;
    let secrets = app.state::<AppSecrets>();
    variables::state(
        tree.storage(),
        collection_id,
        &globals,
        secrets.store.as_ref(),
    )
}

/// Aperçu d'un gabarit : texte rendu et provenance de chaque variable.
#[command]
async fn resolve_preview(
    app: App,
    collection_id: String,
    path: String,
    template: String,
) -> Result<TemplatePreview, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let loaded = load_variables(&app, &tree, &collection_id, &path)?;
        variables::preview_template(&loaded, &template)
    })
    .await
}

/// Environnements, variables globales et portée collection.
#[command]
async fn environments_list(
    app: App,
    collection_id: String,
) -> Result<EnvironmentsState, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        environments_state(&app, &collection_id, &tree)
    })
    .await
}

/// Active un environnement (`None` : aucun).
#[command]
async fn environment_activate(
    app: App,
    collection_id: String,
    id: Option<String>,
) -> Result<EnvironmentsState, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        variables::activate_environment(tree.storage(), id.as_deref())?;
        environments_state(&app, &collection_id, &tree)
    })
    .await
}

/// Enregistre un environnement (créé si `path` est absent).
#[command]
async fn environment_save(
    app: App,
    collection_id: String,
    environment: JsonValue,
    path: Option<String>,
) -> Result<EnvironmentsState, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        variables::save_environment(tree.storage(), &environment.0, path.as_deref())?;
        environments_state(&app, &collection_id, &tree)
    })
    .await
}

/// Supprime un environnement.
#[command]
async fn environment_delete(
    app: App,
    collection_id: String,
    path: String,
) -> Result<EnvironmentsState, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        variables::delete_environment(tree.storage(), &path)?;
        environments_state(&app, &collection_id, &tree)
    })
    .await
}

/// Change la valeur courante d'une variable (`scope`: `collection` ou `environment`).
#[command]
#[allow(clippy::too_many_arguments)]
async fn variable_set_current(
    app: App,
    collection_id: String,
    scope: String,
    environment_id: Option<String>,
    name: String,
    value: Option<String>,
) -> Result<EnvironmentsState, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        variables::set_current(
            tree.storage(),
            &scope,
            environment_id.as_deref(),
            &name,
            value.as_deref(),
        )?;
        environments_state(&app, &collection_id, &tree)
    })
    .await
}

/// État des secrets d'équipe `age` (clé publique, destinataires, fichiers).
#[command]
async fn team_state(app: App, collection_id: String) -> Result<TeamState, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let secrets = app.state::<AppSecrets>();
        team::state(tree.storage(), secrets.store.as_ref())
    })
    .await
}

/// Ajoute un destinataire aux secrets d'équipe et re-chiffre les fichiers `.age`.
#[command]
async fn team_recipient_add(
    app: App,
    collection_id: String,
    name: String,
    public_key: String,
) -> Result<TeamState, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let secrets = app.state::<AppSecrets>();
        team::add_recipient(tree.storage(), secrets.store.as_ref(), &name, &public_key)?;
        team::state(tree.storage(), secrets.store.as_ref())
    })
    .await
}

/// Retire un destinataire (nom ou clé publique) et re-chiffre les fichiers `.age`.
#[command]
async fn team_recipient_remove(
    app: App,
    collection_id: String,
    name_or_key: String,
) -> Result<TeamState, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let secrets = app.state::<AppSecrets>();
        team::remove_recipient(tree.storage(), secrets.store.as_ref(), &name_or_key)?;
        team::state(tree.storage(), secrets.store.as_ref())
    })
    .await
}

/// Écrit (ou retire) un secret d'équipe pour un environnement, chiffré pour tous.
#[command]
async fn team_secret_set(
    app: App,
    collection_id: String,
    environment_path: String,
    name: String,
    value: Option<String>,
) -> Result<TeamState, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let secrets = app.state::<AppSecrets>();
        team::set_team_secret(
            tree.storage(),
            secrets.store.as_ref(),
            &environment_path,
            &name,
            value.as_deref(),
        )?;
        team::state(tree.storage(), secrets.store.as_ref())
    })
    .await
}

/// Remplace (ou crée) une variable globale dans la base globale.
#[command]
async fn global_set(
    app: App,
    name: String,
    value: String,
    secret: bool,
) -> Result<Vec<GlobalVariable>, CoreError> {
    blocking(move || {
        let collections = &app.state::<CollectionsState>().collections;
        collections.set_global(&name, &value, secret)?;
        collections.globals()
    })
    .await
}

/// Supprime une variable globale.
#[command]
async fn global_delete(app: App, name: String) -> Result<Vec<GlobalVariable>, CoreError> {
    blocking(move || {
        let collections = &app.state::<CollectionsState>().collections;
        collections.delete_global(&name)?;
        collections.globals()
    })
    .await
}

/// Enregistre un secret personnel dans le trousseau (jamais renvoyé en clair).
#[command]
fn secret_set(
    app: App,
    collection_id: String,
    env_id: String,
    name: String,
    value: String,
) -> Result<(), CoreError> {
    let key = uf_core::secrets::secret_key(&collection_id, &env_id, &name);
    app.state::<AppSecrets>().store.set(&key, &value)
}

/// Supprime un secret personnel du trousseau.
#[command]
fn secret_delete(
    app: App,
    collection_id: String,
    env_id: String,
    name: String,
) -> Result<(), CoreError> {
    let key = uf_core::secrets::secret_key(&collection_id, &env_id, &name);
    app.state::<AppSecrets>().store.delete(&key)
}

/// Vrai si le secret personnel existe dans le trousseau (sans le révéler).
#[command]
fn secret_status(app: App, collection_id: String, env_id: String, name: String) -> bool {
    let key = uf_core::secrets::secret_key(&collection_id, &env_id, &name);
    app.state::<AppSecrets>().store.get(&key).is_some()
}

/// Diagnostics de la collection (variables non définies, URL en dur, secrets en clair…).
#[command]
async fn collection_lint(app: App, collection_id: String) -> Result<Vec<Diagnostic>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let globals = app.state::<CollectionsState>().collections.globals()?;
        let secrets = app.state::<AppSecrets>();
        let settings = &app.state::<Settings>().store;
        uf_core::lint::collection(
            tree.storage(),
            tree.root(),
            &collection_id,
            &globals,
            secrets.store.as_ref(),
            settings,
        )
    })
    .await
}

/// Taille maximale d'un morceau lu par `uf://body`.
/// Taille maximale d'un morceau de body servi en une fois.
const BODY_CHUNK_MAX: u64 = 16 << 20;

/// Morceau de réponse lu hors de l'IPC.
#[derive(Debug)]
pub struct BodyChunk {
    pub content_type: &'static str,
    /// Taille totale du body, quand `bytes` n'en est qu'un morceau.
    pub size: Option<u64>,
    pub bytes: Vec<u8>,
}

/// Lit `/body/{exec_id}?offset=&len=` ou `/lines/{exec_id}?start=&count=&view=`
/// dans le `BodyStore`, jamais un chemin de fichier. `Ok(None)` : inconnu.
pub fn read_body(app: &App, path: &str, query: &str) -> std::io::Result<Option<BodyChunk>> {
    let text = |name: &str| {
        query
            .split('&')
            .filter_map(|kv| kv.split_once('='))
            .find(|(k, _)| *k == name)
            .map(|(_, v)| v)
    };
    let query = |name: &str| text(name).and_then(|v| v.parse::<u64>().ok());
    let http = app.state::<Http>();
    if let Some(id) = path.strip_prefix("/lines/") {
        let index = id
            .parse::<ExecId>()
            .ok()
            .and_then(|id| http.views.get(id, text("view")?));
        let Some(index) = index else { return Ok(None) };
        let start = query("start").unwrap_or(0);
        let count = query("count").unwrap_or(256).min(4096);
        return Ok(Some(BodyChunk {
            content_type: "application/json",
            size: None,
            bytes: serde_json::to_vec(&index.read(start, count)?)?,
        }));
    }
    let id = path
        .strip_prefix("/body/")
        .and_then(|id| id.parse::<ExecId>().ok());
    let store = http.engine.store();
    let Some((id, size)) = id.and_then(|id| Some((id, store.len(id)?))) else {
        return Ok(None);
    };
    let offset = query("offset").unwrap_or(0);
    let len = query("len").unwrap_or(BODY_CHUNK_MAX).min(BODY_CHUNK_MAX);
    let bytes = store.read(id, offset, len).transpose()?;
    Ok(bytes.map(|bytes| BodyChunk {
        content_type: "application/octet-stream",
        size: Some(size),
        bytes,
    }))
}

/// Cherche `query` dans une collection (`collection_id`) ou dans toutes ;
/// les occurrences arrivent par `on_hit`. Renvoie leur nombre.
#[command]
async fn search(
    app: App,
    query: String,
    collection_id: Option<String>,
    on_hit: Channel<SearchHit>,
) -> Result<u32, CoreError> {
    blocking(move || {
        let manager = app.state::<CollectionsState>();
        let rows = match collection_id {
            Some(id) => vec![manager.collections.row(&id)?],
            None => manager.collections.rows()?,
        };
        let roots: Vec<(String, PathBuf)> = rows
            .into_iter()
            .map(|r| (r.id, PathBuf::from(r.path)))
            .collect();
        let refs: Vec<(String, &Path)> = roots
            .iter()
            .map(|(id, p)| (id.clone(), p.as_path()))
            .collect();
        let trees = app.state::<Trees>();
        trees.search_cancel.store(false, Ordering::Relaxed);
        let sink = Mutex::new(on_hit);
        let count = uf_core::search::content(
            &refs,
            &query,
            |hit| {
                let _ = sink.lock().expect("verrou").send(hit);
            },
            &trees.search_cancel,
        );
        Ok(count as u32)
    })
    .await
}

/// Annule la recherche en cours.
#[command]
fn search_cancel(trees: State<'_, Trees>) {
    trees.search_cancel.store(true, Ordering::Relaxed);
}

/// Aperçu du dernier remplacement : plan gardé côté cœur jusqu'à l'application.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
struct ReplacePreview {
    id: u32,
    edits: Vec<FileEdit>,
    skipped: Vec<ReplaceSkip>,
}

/// Dernier aperçu en attente et dernier remplacement annulable (plan et
/// indices appliqués, avec le contenu d'origine en mémoire).
#[derive(Default)]
struct Replacements {
    state: Mutex<ReplacementsState>,
}

#[derive(Default)]
struct ReplacementsState {
    next_id: u32,
    pending: Option<(u32, ReplacePlan)>,
    undo: Option<(ReplacePlan, Vec<usize>)>,
}

/// Stockages des collections touchées par un remplacement.
struct ReplaceStorages {
    roots: Vec<(String, PathBuf)>,
    storages: Vec<FsStorage>,
}

impl ReplaceStorages {
    fn new(roots: Vec<(String, PathBuf)>) -> Self {
        let storages = roots.iter().map(|(_, root)| FsStorage::new(root)).collect();
        Self { roots, storages }
    }

    fn sources(&self) -> Vec<ReplaceSource<'_>> {
        self.roots
            .iter()
            .zip(&self.storages)
            .map(|((id, _), storage)| ReplaceSource {
                collection_id: id,
                storage,
            })
            .collect()
    }
}

fn replace_storages(
    collections: &Collections,
    ids: &[String],
) -> Result<ReplaceStorages, CoreError> {
    let roots = ids
        .iter()
        .map(|id| {
            collections
                .row(id)
                .map(|row| (id.clone(), PathBuf::from(row.path)))
        })
        .collect::<Result<Vec<_>, _>>()?;
    Ok(ReplaceStorages::new(roots))
}

fn replace_ids(plan: &ReplacePlan) -> Vec<String> {
    let mut ids: Vec<String> = plan
        .edits
        .iter()
        .map(|edit| edit.collection_id.clone())
        .collect();
    ids.sort_unstable();
    ids.dedup();
    ids
}

/// Prépare un remplacement dans une collection ou toutes : aperçu par fichier
/// (lignes avant/après), sans écrire. Le plan reste en mémoire pour l'application.
#[command]
async fn search_replace_plan(
    app: App,
    query: String,
    replacement: String,
    regex: bool,
    collection_id: Option<String>,
) -> Result<ReplacePreview, CoreError> {
    blocking(move || {
        let manager = app.state::<CollectionsState>();
        let ids: Vec<String> = match collection_id {
            Some(id) => vec![id],
            None => manager
                .collections
                .rows()?
                .into_iter()
                .map(|row| row.id)
                .collect(),
        };
        let storages = replace_storages(&manager.collections, &ids)?;
        let sources = storages.sources();
        let plan = uf_core::search::replace_plan(&sources, &query, &replacement, regex)?;
        let edits = plan.edits.clone();
        let skipped = plan.skipped.clone();
        let replacements = app.state::<Replacements>();
        let mut session = replacements.state.lock().expect("verrou");
        session.next_id = session.next_id.wrapping_add(1);
        if session.next_id == 0 {
            session.next_id = 1;
        }
        let id = session.next_id;
        session.pending = Some((id, plan));
        Ok(ReplacePreview { id, edits, skipped })
    })
    .await
}

/// Applique les fichiers sélectionnés (indices dans les aperçus) du plan en
/// attente. Refuse un plan périmé ou un fichier modifié depuis l'aperçu.
#[command]
async fn search_replace_apply(
    app: App,
    id: u32,
    selected: Vec<u32>,
) -> Result<ReplaceApplied, CoreError> {
    blocking(move || {
        let manager = app.state::<CollectionsState>();
        let replacements = app.state::<Replacements>();
        let mut session = replacements.state.lock().expect("verrou");
        let Some((pending_id, plan)) = session.pending.as_ref() else {
            return Err(CoreError::new("replace-plan-unknown"));
        };
        if *pending_id != id {
            return Err(CoreError::new("replace-plan-unknown"));
        }
        let storages = replace_storages(&manager.collections, &replace_ids(plan))?;
        let sources = storages.sources();
        let selected: Vec<usize> = selected.into_iter().map(|index| index as usize).collect();
        let applied = plan.apply(&sources, &selected)?;
        let plan = session
            .pending
            .take()
            .map(|(_, plan)| plan)
            .expect("plan en attente");
        session.undo = Some((plan, selected));
        Ok(applied)
    })
    .await
}

/// Annule le dernier remplacement appliqué en réécrivant le contenu d'origine
/// gardé en mémoire ; refuse si un fichier a changé depuis.
#[command]
async fn search_replace_undo(app: App) -> Result<ReplaceApplied, CoreError> {
    blocking(move || {
        let manager = app.state::<CollectionsState>();
        let replacements = app.state::<Replacements>();
        let mut session = replacements.state.lock().expect("verrou");
        let Some((plan, applied)) = session.undo.as_ref() else {
            return Err(CoreError::new("replace-nothing-pending"));
        };
        let storages = replace_storages(&manager.collections, &replace_ids(plan))?;
        let sources = storages.sources();
        let result = plan.undo(&sources, applied)?;
        session.undo = None;
        // Un aperçu calculé après le remplacement ne vaut plus rien.
        session.pending = None;
        Ok(result)
    })
    .await
}

/// Import en attente : aperçu affiché, pas encore écrit (plan 22).
#[derive(Default)]
struct PendingImport(Mutex<(uf_core::convert::Input, Vec<uf_core::convert::Import>)>);

/// Résultat d'un import appliqué : nouvelles collections, ou dossier créé.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
struct ImportApplied {
    collections: Vec<Added>,
    folder: Option<String>,
}

fn import_preview(app: &App, input: uf_core::convert::Input) -> Result<ImportSummary, CoreError> {
    let imports = uf_core::import::preview(&input)?;
    let summary = uf_core::import::summary_all(&imports);
    *app.state::<PendingImport>().0.lock().expect("verrou") = (input, imports);
    Ok(summary)
}

/// Choisit un fichier à importer et en renvoie l'aperçu ; `None` si annulé.
#[command]
async fn import_pick_file(app: App) -> Result<Option<ImportSummary>, CoreError> {
    blocking(move || {
        let Some(path) = app.host().pick_file("", &[]) else {
            return Ok(None);
        };
        let input = uf_core::import::read_input(&path)?;
        import_preview(&app, input).map(Some)
    })
    .await
}

/// Aperçu d'un texte collé (commande cURL, JSON, YAML, SDL).
#[command]
async fn import_text(app: App, name: String, text: String) -> Result<ImportSummary, CoreError> {
    blocking(move || import_preview(&app, uf_core::convert::Input::new(name, text))).await
}

/// Télécharge `url` (saisie par l'utilisateur) puis en renvoie l'aperçu.
#[command]
async fn import_url(app: App, url: String) -> Result<ImportSummary, CoreError> {
    blocking(move || {
        let input = uf_core::import::download_input(&app.state::<Http>().engine, &url)?;
        import_preview(&app, input)
    })
    .await
}

/// Télécharge les schémas que l'aperçu dit manquants, puis renvoie l'aperçu complété.
#[command]
async fn import_fetch(app: App) -> Result<ImportSummary, CoreError> {
    blocking(move || {
        let (mut input, missing) = {
            let pending = app.state::<PendingImport>();
            let pending = pending.0.lock().expect("verrou");
            let missing: Vec<String> = pending.1.iter().flat_map(|i| i.missing.clone()).collect();
            (pending.0.clone(), missing)
        };
        if missing.is_empty() {
            return Err(CoreError::new("import-nothing-pending"));
        }
        uf_core::import::fetch_missing(&app.state::<Http>().engine, &mut input, &missing)?;
        import_preview(&app, input)
    })
    .await
}

/// Écrit l'import en attente : dans la collection `collection_id` (nouveau dossier
/// sous `parent`), ou dans une nouvelle collection du dossier par défaut.
#[command]
async fn import_apply(
    app: App,
    collection_id: Option<String>,
    parent: Option<String>,
) -> Result<ImportApplied, CoreError> {
    blocking(move || {
        let imports = std::mem::take(&mut app.state::<PendingImport>().0.lock().expect("verrou").1);
        if imports.is_empty() {
            return Err(CoreError::new("import-nothing-pending"));
        }
        let secrets = app.state::<AppSecrets>().store.clone();
        match collection_id {
            Some(id) => {
                let (tree, subscribers) = open_tree(&app, &id, None)?;
                let mut folder = Ok(None);
                for import in &imports {
                    folder = uf_core::import::apply_into(&tree, import, parent.as_deref());
                    if folder.is_err() {
                        break;
                    }
                    uf_core::import::store_secrets(secrets.as_ref(), &id, import)?;
                }
                broadcast(&subscribers, &tree.snapshot());
                Ok(ImportApplied {
                    collections: Vec::new(),
                    folder: folder?,
                })
            }
            None => {
                let mut collections = Vec::new();
                for import in &imports {
                    let parent = parent_dir(app.state(), None);
                    let dir = uf_core::collections::free_dir(&parent, &import.name);
                    uf_core::import::apply_new(import, &dir)?;
                    let added = app.state::<CollectionsState>().collections.add(&dir)?;
                    let id = &added.collection.row.id;
                    uf_core::import::store_secrets(secrets.as_ref(), id, import)?;
                    collections.push(added);
                }
                Ok(ImportApplied {
                    collections,
                    folder: None,
                })
            }
        }
    })
    .await
}

/// Export écrit : ce que le format de destination ne garde pas.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
struct ExportWritten {
    path: String,
    approximations: Vec<uf_core::import::ImportNote>,
    ignored: Vec<uf_core::import::ImportNote>,
}

/// Spécifications de la collection et leurs liens (plan 53).
#[command]
async fn spec_list(app: App, collection_id: String) -> Result<Specs, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        specs::list(&tree)
    })
    .await
}

/// Texte d'une spécification.
#[command]
async fn spec_read(app: App, collection_id: String, path: String) -> Result<String, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        specs::read(&tree, &path)
    })
    .await
}

/// Enregistre une spécification, même incomplète.
#[command]
async fn spec_save(
    app: App,
    collection_id: String,
    path: String,
    text: String,
) -> Result<(), CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        specs::save(&tree, &path, &text)
    })
    .await
}

/// Lie une spécification à un dossier (absent : la collection), ou retire le lien.
#[command]
async fn spec_link(
    app: App,
    collection_id: String,
    folder: Option<String>,
    spec: Option<String>,
) -> Result<(), CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        specs::link(&tree, folder.as_deref(), spec.as_deref())
    })
    .await
}

/// Relit le texte en cours d'édition d'une spécification.
#[command]
async fn spec_check(
    app: App,
    collection_id: String,
    path: String,
    text: String,
) -> Result<SpecReport, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        specs::check(&tree, &path, Some(&text))
    })
    .await
}

/// Clés permises à un endroit du document, d'après sa version.
#[command]
fn spec_complete(text: String, path: Vec<String>) -> Vec<SpecKey> {
    specs::complete(&text, &path)
}

/// Ce que la spécification changerait dans les requêtes.
#[command]
async fn spec_sync_preview(
    app: App,
    collection_id: String,
    folder: Option<String>,
) -> Result<Vec<SpecChange>, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        specs::preview(&tree, folder.as_deref())
    })
    .await
}

/// Applique les changements choisis.
#[command]
async fn spec_sync_apply(
    app: App,
    collection_id: String,
    folder: Option<String>,
    keys: Vec<String>,
) -> Result<SpecSynced, CoreError> {
    blocking(move || {
        let (tree, subscribers) = open_tree(&app, &collection_id, None)?;
        let done = specs::apply(&tree, folder.as_deref(), &keys);
        broadcast(&subscribers, &tree.snapshot());
        done
    })
    .await
}

/// Spécification réécrite d'après les requêtes, sans l'enregistrer.
#[command]
async fn spec_update(
    app: App,
    collection_id: String,
    folder: Option<String>,
) -> Result<SpecUpdate, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        specs::update(&tree, folder.as_deref())
    })
    .await
}

/// Exporte la collection (ou le dossier `folder`) au format `format` ; `None` si
/// l'utilisateur annule. Un export de plusieurs fichiers va dans un nouveau
/// dossier, à l'endroit choisi. `html-docs` : site de documentation (plan 56).
#[command]
async fn collection_export(
    app: App,
    collection_id: String,
    folder: Option<String>,
    format: String,
) -> Result<Option<ExportWritten>, CoreError> {
    blocking(move || {
        if format == "html-docs" {
            return docs_export(&app, &collection_id);
        }
        let format = uf_core::import::export_format(&format)?;
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        let export = uf_core::import::export(&tree, folder.as_deref(), format)?;
        let name = &export.files[0].0;
        let shown = if export.files.len() > 1 {
            let Some(picked) = app.host().pick_folder() else {
                return Ok(None);
            };
            let stem = name.split('.').next().unwrap_or(name);
            let dir = uf_core::collections::free_dir(&picked, stem);
            std::fs::create_dir_all(&dir).map_err(|e| {
                CoreError::new("io")
                    .arg("path", dir.display().to_string())
                    .arg("message", e.to_string())
            })?;
            uf_core::import::write_export(&export, &dir.join(name))?;
            dir.display().to_string()
        } else {
            let saved = app.host().save_file(name, &mut |path| {
                uf_core::import::write_export(&export, path).map(drop)
            })?;
            let Some(saved) = saved else {
                return Ok(None);
            };
            saved
        };
        Ok(Some(ExportWritten {
            path: shown,
            approximations: uf_core::import::notes(&export.report.approximations),
            ignored: uf_core::import::notes(&export.report.ignored),
        }))
    })
    .await
}

/// Site de documentation de la collection, dans un nouveau dossier.
fn docs_export(app: &App, collection_id: &str) -> Result<Option<ExportWritten>, CoreError> {
    let (tree, _) = open_tree(app, collection_id, None)?;
    let secrets: Vec<String> = variables::collection_secrets(
        &tree,
        &app.state::<CollectionsState>().collections.globals()?,
        app.state::<AppSecrets>().store.as_ref(),
        collection_id,
        &[],
    )?
    .into_iter()
    .collect();
    let Some(parent) = app.host().pick_folder() else {
        return Ok(None);
    };
    let stem = tree
        .root()
        .file_name()
        .map_or_else(|| "api".into(), |name| name.to_string_lossy());
    let dir = uf_core::collections::free_dir(&parent, &format!("{stem}-docs"));
    uf_core::docs::export(&tree, &dir, &secrets)?;
    Ok(Some(ExportWritten {
        path: dir.display().to_string(),
        approximations: Vec::new(),
        ignored: Vec::new(),
    }))
}

/// Requête (brouillon JSON) d'une commande cURL collée dans la barre d'URL.
#[command]
fn curl_to_request(text: String) -> Result<JsonValue, CoreError> {
    uf_core::import::curl_request(&text).map(JsonValue)
}

/// Dialogue natif de choix de dossier.
#[command]
async fn pick_folder(app: App) -> Option<String> {
    blocking(move || Ok(app.host().pick_folder()))
        .await
        .ok()
        .flatten()
        .map(|path| path.to_string_lossy().into_owned())
}

/// Dialogue natif de choix de fichier ; `extensions` vide : tous.
#[command]
async fn pick_file(app: App, extensions: Vec<String>) -> Option<String> {
    blocking(move || {
        let extensions: Vec<&str> = extensions.iter().map(String::as_str).collect();
        let label = extensions.join(", ");
        Ok(app.host().pick_file(&label, &extensions))
    })
    .await
    .ok()
    .flatten()
    .map(|path| path.to_string_lossy().into_owned())
}

/// Vérifie un chemin écrit par l'utilisateur, relatif à la collection s'il y en a une.
#[command]
async fn path_check(
    app: App,
    path: String,
    collection_id: Option<String>,
    folder: bool,
) -> Result<PathCheck, CoreError> {
    blocking(move || {
        let tree = collection_id
            .map(|id| open_tree(&app, &id, None))
            .transpose()?;
        let base = tree.as_ref().map(|(tree, _)| tree.root());
        Ok(uf_core::paths::check(&path, base, folder))
    })
    .await
}

/// Crée un dossier écrit par l'utilisateur.
#[command]
async fn folder_create(path: String) -> Result<(), CoreError> {
    blocking(move || uf_core::paths::create_folder(&path)).await
}

/// Montre un dossier dans l'explorateur du système.
#[command]
async fn folder_open(app: App, path: String) -> Result<(), CoreError> {
    blocking(move || {
        let path = uf_core::collections::expand_home(&path);
        if !path.is_dir() {
            return Err(CoreError::new("path-not-found").arg("path", path.display().to_string()));
        }
        app.host()
            .open_url(&path.to_string_lossy())
            .map_err(|error| CoreError::new("open-failed").arg("message", error))
    })
    .await
}

/// Copie un fichier dans la collection et rend son chemin relatif.
#[command]
async fn file_adopt(app: App, collection_id: String, path: String) -> Result<String, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::paths::adopt(tree.root(), &uf_core::collections::expand_home(&path))
    })
    .await
}

/// Même chose pour un fichier déposé, dont la page n'a que le contenu (base64).
#[command]
async fn file_adopt_content(
    app: App,
    collection_id: String,
    name: String,
    content: String,
) -> Result<String, CoreError> {
    blocking(move || {
        let (tree, _) = open_tree(&app, &collection_id, None)?;
        uf_core::paths::adopt_base64(tree.root(), &name, &content)
    })
    .await
}

/// Enregistre `text` dans un fichier choisi par l'utilisateur ; `false` si annulé.
#[command]
async fn save_text(app: App, name: String, text: String) -> Result<bool, CoreError> {
    blocking(move || save_file(&app, &name, &text)).await
}

/// Toutes les commandes de l'application.
pub fn commands() -> Vec<Command> {
    macro_rules! commands {
        ($($($name:ident)::+),* $(,)?) => {
            vec![$($($name)::+::command()),*]
        };
    }
    #[cfg_attr(target_os = "wasi", allow(unused_mut))]
    let mut commands = commands![
        app_info,
        feedback_info,
        feedback_check,
        feedback_send,
        ui_ready,
        system_fonts,
        palette_search,
        open_window,
        settings_get,
        settings_set,
        settings_reset,
        settings_watch,
        themes_list,
        theme_get,
        themes_watch,
        collections_list,
        collection_create,
        import_pick_file,
        import_text,
        import_url,
        import_fetch,
        import_apply,
        collection_export,
        curl_to_request,
        collection_add,
        collection_unpushed,
        collection_remove,
        collection_relocate,
        collection_set,
        favorite_toggle,
        favorites_list,
        favorites_reorder,
        recents_list,
        collection_opened,
        collections_export,
        collections_import,
        ui_state_get,
        ui_state_set,
        pick_folder,
        pick_file,
        path_check,
        folder_create,
        folder_open,
        file_adopt,
        file_adopt_content,
        save_text,
        collection_open,
        item_create,
        item_rename,
        item_duplicate,
        item_delete,
        item_move,
        search,
        search_cancel,
        search_replace_plan,
        search_replace_apply,
        search_replace_undo,
        request_read,
        request_save,
        request_implicit_headers,
        item_context,
        item_usages,
        folder_docs,
        folder_docs_save,
        request_verifies_tls,
        request_desktop_only,
        request_send,
        request_cancel,
        request_accept,
        request_receive,
        request_continue,
        request_auth,
        codegen,
        codegen_generators,
        oauth_token_status,
        oauth_token_obtain,
        oauth_token_cancel,
        oauth_token_revoke,
        oauth_token_delete,
        response_jsonpath,
        response_table,
        response_lines,
        response_xml,
        response_save,
        response_formatted,
        response_page,
        history_query,
        history_get,
        history_clear,
        history_replay,
        history_save,
        response_diff,
        response_diff_ignores,
        response_diff_ignore_add,
        response_diff_ignore_remove,
        open_external,
        resolve_preview,
        environments_list,
        environment_activate,
        environment_save,
        environment_delete,
        variable_set_current,
        global_set,
        global_delete,
        secret_set,
        settings_schema,
    ];
    // Hors de la version web réduite (plan 83) : absentes du fichier que la page charge.
    #[cfg(not(target_os = "wasi"))]
    commands.extend(commands![
        settings_import,
        settings_export,
        theme_save,
        theme_delete,
        theme_export,
        theme_import_vscode,
        theme_schema,
        plugins::plugins_list,
        plugins::plugin_pick,
        plugins::plugin_install,
        plugins::plugin_enable,
        plugins::plugin_uninstall,
        plugins::plugin_exporters,
        spec_list,
        spec_read,
        spec_save,
        spec_link,
        spec_check,
        spec_complete,
        spec_sync_preview,
        spec_sync_apply,
        spec_update,
        collection_clone,
        collection_clone_cancel,
        collection_trust,
        notes_list,
        note_save,
        note_delete,
        git_people,
        script_lint,
        script_convert,
        assertion_generate,
        snapshot_save,
        realtime_open,
        realtime_send,
        realtime_close,
        realtime_archive,
        realtime_events,
        realtime_compare,
        realtime_export,
        oauth_tokens_list,
        response_schema,
        response_graphql,
        grpc_describe,
        grpc_message,
        grpc_save_schema,
        soap_describe,
        soap_generate,
        soap_validate,
        soap_hints,
        xml_format,
        response_inspection,
        graphql_schema,
        graphql_validate,
        graphql_selection,
        graphql_edit,
        graphql_save_schema,
        asks::git_ask_watch,
        asks::git_ask_answer,
        history_diff,
        response_diff_ignores_set,
        matrix_send,
        cookies_list,
        cookie_set,
        cookie_delete,
        cookies_clear,
        cookies_import,
        cookies_export,
        git_overview,
        git_status,
        git_log,
        git_graph,
        git_commit_diff,
        git_branches,
        git_stage,
        git_unstage,
        git_discard,
        git_commit,
        git_switch,
        git_branch_create,
        git_branch_delete,
        git_merge,
        git_fetch,
        git_pull,
        git_push,
        git_stash_push,
        git_stash_pop,
        git_stash_drop,
        git_compare,
        git_conflicts,
        git_resolve,
        git_continue,
        git_abort,
        git_driver_installed,
        git_driver_install,
        secret_scan,
        secret_scan_allow,
        secret_convert,
        git_file_diff,
        git_stage_lines,
        git_checkout,
        git_branch_at,
        git_cherry_pick,
        git_revert,
        git_reset,
        git_reset_preview,
        git_reflog,
        git_undo_preview,
        git_undo,
        git_reflog_preview,
        git_reflog_restore,
        git_tags,
        git_tag_create,
        git_tag_delete,
        git_tag_push,
        git_tag_delete_remote,
        git_branch_rename,
        git_branch_unmerged,
        git_branch_delete_remote,
        git_set_upstream,
        git_rebase,
        git_rebase_plan,
        git_rebase_preview,
        git_rebase_interactive,
        git_remote_branches,
        git_remotes,
        git_remote_add,
        git_remote_set,
        git_remote_remove,
        git_push_force_with_lease,
        git_stash_list,
        git_stash_show,
        git_stash_apply,
        git_read_ignore,
        git_write_ignore,
        git_extras,
        git_commit_url,
        git_branch_url,
        item_history,
        item_compare,
        item_restore,
        field_blame,
        team_state,
        team_recipient_add,
        team_recipient_remove,
        team_secret_set,
        secret_delete,
        secret_status,
        collection_lint,
        run_start,
        run_cancel,
        run_report,
        load_state,
        load_save,
        load_delete,
        load_start,
        load_compare,
        load_export,
        load_k6,
        automation_read,
        automation_save,
        automation_check,
        automation_run,
        automation_control,
        automation_runs,
        automation_response,
        automation_resumable,
        output_tracked,
        output_ignore,
        run_pick_data,
        watch_start,
        watch_stop,
        watch_history,
        mock::mock_start,
        mock::mock_stop,
        mock::mock_info,
        mock::mock_requests,
        capture::capture_status,
        capture::capture_start,
        capture::capture_stop,
        capture::capture_list,
        capture::capture_detail,
        capture::capture_clear,
        capture::capture_import,
        capture::capture_export,
        capture::capture_ca_save,
        capture::capture_ca_install,
        capture::capture_ca_uninstall,
        agents::agent_server_sync,
        agents::agent_server_watch,
        agents::agent_server_answer,
        agents::agent_calls,
        assistant::assistant_status,
        assistant::assistant_send,
        assistant::assistant_apply,
    ]);
    commands
}

#[cfg(not(target_os = "wasi"))]
/// Types et client TypeScript générés depuis Rust, pour `packages/ui/src/bindings.ts`.
pub fn bindings() -> Result<String, Box<dyn std::error::Error>> {
    let types = specta::Types::default()
        .register::<uf_core::AppInfo>()
        .register::<uf_core::CoreError>()
        .register::<Match>()
        .register::<Effective>()
        .register::<Layer>()
        .register::<CollectionInfo>()
        .register::<Added>()
        .register::<ImportReport>()
        .register::<ImportSummary>()
        .register::<ImportApplied>()
        .register::<ExportWritten>()
        .register::<ScriptConverted>()
        .register::<Finding>()
        .register::<ScanReport>()
        .register::<Converted>()
        .register::<CodegenOptions>()
        .register::<ItemRef>()
        .register::<DesktopOnly>()
        .register::<CloneProgress>()
        .register::<TreeSnapshot>()
        .register::<SearchHit>()
        .register::<FileEdit>()
        .register::<ReplaceSkip>()
        .register::<ReplaceApplied>()
        .register::<ReplacePreview>()
        .register::<ExecEvent>()
        .register::<LiveUpdate>()
        .register::<ArchivedSession>()
        .register::<SequenceRow>()
        .register::<OAuthTokenInfo>()
        .register::<OAuthProgress>()
        .register::<ImplicitHeader>()
        .register::<EffectiveAuth>()
        .register::<Matches>()
        .register::<TablePage>()
        .register::<ResponseRef>()
        .register::<DiffSummary>()
        .register::<uf_core::response::diff::DiffFormat>()
        .register::<Change>()
        .register::<MatrixEvent>()
        .register::<HistoryDetail>()
        .register::<HistoryQuery>()
        .register::<HistoryRow>()
        .register::<CookieDraft>()
        .register::<CookieView>()
        .register::<GitOverview>()
        .register::<FileStatus>()
        .register::<CommitRow>()
        .register::<BranchRow>()
        .register::<GraphPage>()
        .register::<uf_core::git::FileDiff>()
        .register::<ItemDiff>()
        .register::<ConflictFile>()
        .register::<Resolution>()
        .register::<FileVersion>()
        .register::<uf_core::git_semantic::FieldVersion>()
        .register::<TodoItem>()
        .register::<uf_core::git::TodoAction>()
        .register::<RebasePreview>()
        .register::<uf_core::git::RebasePreviewItem>()
        .register::<ItemComparison>()
        .register::<FilePatch>()
        .register::<uf_core::git::FileStat>()
        .register::<ResetMode>()
        .register::<RestorePreview>()
        .register::<ReflogEntry>()
        .register::<TagRow>()
        .register::<RemoteRow>()
        .register::<StashRow>()
        .register::<RepoExtras>()
        .register::<LinesInfo>()
        .register::<GraphqlDiagnostic>()
        .register::<GraphqlParts>()
        .register::<Vec<GrpcService>>()
        .register::<GrpcMessage>()
        .register::<SoapDescription>()
        .register::<SoapDiagnostic>()
        .register::<SoapHint>()
        .register::<XmlResponse>()
        .register::<uf_core::exec::Inspection>()
        .register::<GraphqlEdit>()
        .register::<GraphqlSelection>()
        .register::<GlobalVariable>()
        .register::<EnvironmentsState>()
        .register::<TemplatePreview>()
        .register::<Diagnostic>()
        .register::<TeamState>()
        .register::<uf_core::scripts::ScriptReport>()
        .register::<uf_core::script::ScriptDiagnostic>()
        .register::<uf_core::script::ScriptFailure>()
        .register::<uf_core::script::TestResult>()
        .register::<uf_core::script::LogEntry>()
        .register::<uf_core::script::SentRequest>()
        .register::<uf_core::script::Phase>()
        .register::<RunRequest>()
        .register::<RunData>()
        .register::<RunEvent>()
        .register::<RunReport>()
        .register::<LoadEvent>()
        .register::<LoadState>()
        .register::<LoadComparison>()
        .register::<AutoEvent>()
        .register::<AutomationAction>()
        .register::<AutomationStart>()
        .register::<AutomationReport>()
        .register::<Resumable>()
        .register::<StepResponse>()
        .register::<uf_core::watch_run::WatchRun>()
        .register::<uf_core::watch_run::WatchTarget>()
        .register::<uf_core::watch_run::WatchTriggers>()
        .register::<uf_core::watch_run::WatchRecord>()
        .register::<uf_core::watch_run::WatchTest>()
        .register::<uf_core::watch_run::WatchEvent>();
    let types = types
        .register::<mock::MockStatus>()
        .register::<uf_mock::MockInfo>()
        .register::<uf_mock::MockRequest>()
        .register::<CodegenGenerator>()
        .register::<uf_core::plugins::PluginChoice>()
        .register::<uf_core::plugins::PluginInfo>()
        .register::<uf_core::plugins::PluginOffer>()
        .register::<uf_core::plugins::Provided>()
        .register::<capture::CaptureStatus>()
        .register::<uf_proxy::Capture>()
        .register::<uf_proxy::CaptureBody>()
        .register::<uf_proxy::CaptureDetail>()
        .register::<uf_proxy::CaptureHeader>()
        .register::<uf_proxy::CaptureKind>()
        .register::<uf_proxy::CaptureMessage>()
        .register::<uf_proxy::CapturePage>()
        .register::<uf_proxy::CaptureQuery>()
        .register::<uf_proxy::CaptureState>()
        .register::<asks::GitAsk>()
        .register::<uf_core::specs::Specs>()
        .register::<uf_core::specs::SpecReport>()
        .register::<uf_core::specs::SpecKey>()
        .register::<uf_core::specs::SpecChange>()
        .register::<uf_core::specs::SpecSynced>()
        .register::<uf_core::specs::SpecUpdate>()
        .register::<agents::AgentEvent>()
        .register::<agents::AgentServer>()
        .register::<uf_core::db::AgentCall>()
        .register::<uf_core::assistant::AssistantOutcome>()
        .register::<uf_core::assistant::Proposal>()
        .register::<assistant::AssistantStatus>()
        .register::<Theme>()
        .register::<ThemeInfo>()
        .register::<uf_core::theme::ThemeSource>();
    typescript::export(&commands(), types)
}

/// Démarre l'application : base globale, moteurs, paramètres et sessions.
#[cfg(not(target_os = "wasi"))]
pub fn start(host: Arc<dyn Host>) -> App {
    start_with(host, Arc::new(KeyringStore::new()))
}

/// À appeler avant tout, avec les arguments du programme : voir
/// [`uf_core::git::askpass::helper`].
#[cfg(not(target_os = "wasi"))]
pub fn git_helper(words: &[std::ffi::OsString]) -> Option<std::process::ExitCode> {
    uf_core::git::askpass::helper(words)
}

/// [`start`] avec un autre trousseau que celui du système.
pub fn start_with(host: Arc<dyn Host>, secrets: Arc<dyn SecretStore>) -> App {
    // Base globale illisible : l'app démarre quand même, sur une base en mémoire.
    let collections = Collections::open_global()
        .or_else(|_| Collections::in_memory())
        .expect("base SQLite en mémoire");
    let engine = Arc::new(HttpEngine::start());
    let app = AppBuilder::default();
    #[cfg(not(target_os = "wasi"))]
    let app = app
        .manage(agents::Agents::default())
        .manage(mock::MockServerState::default())
        .manage(capture::Capturing::default());
    let settings = Arc::new(SettingsStore::new(SettingsFiles::system()));
    let store = settings.clone();
    uf_core::git::set_preferences(Box::new(move || {
        let Some(git) = store.resolve().settings.git else {
            return uf_core::git::Preferences::default();
        };
        let filled = |value: Option<String>| value.filter(|value| !value.trim().is_empty());
        uf_core::git::Preferences {
            name: filled(git.user_name),
            email: filled(git.user_email),
            branch: filled(git.default_branch),
        }
    }));
    app.manage(Settings {
        store: settings,
        subscribers: Mutex::new(Vec::new()),
        watcher: Mutex::new(None),
    })
    .manage(Themes {
        set: ThemeSet::system(),
        subscribers: Mutex::new(Vec::new()),
        watcher: Mutex::new(None),
    })
    .manage(CollectionsState {
        collections: Arc::new(collections),
        cancel: AtomicBool::new(false),
    })
    .manage(Trees::default())
    .manage(asks::GitAsks::default())
    .manage(plugins::PendingPlugin::default())
    .manage(Replacements::default())
    .manage(Runs::default())
    .manage(OAuthLogin::default())
    .manage(PendingImport::default())
    .manage(Scripting {
        pool: Arc::new(ScriptPool::new(None)),
    })
    .manage(AppSecrets {
        store: secrets.clone(),
    })
    .manage(Reflected::default())
    .manage(LiveSessions {
        realtime: Realtime {
            engine: Arc::new(RealtimeEngine::start()),
            http: engine.clone(),
        },
        open: Mutex::default(),
    })
    .manage(Http {
        streams: Streams::new(engine.clone(), secrets),
        unfinished: Mutex::default(),
        stopped: std::sync::Condvar::new(),
        engine,
        views: uf_core::body::LineViews::new(
            uf_model::platform::temp_dir().join(format!(
                "u-fetch-views-{}",
                uf_model::platform::process_id()
            )),
            8,
        ),
    })
    .build(host)
}

#[cfg(not(target_os = "wasi"))]
/// Fermeture : la capture ne laisse rien derrière elle.
pub fn stop(app: &App) {
    app.state::<capture::Capturing>().erase();
}
