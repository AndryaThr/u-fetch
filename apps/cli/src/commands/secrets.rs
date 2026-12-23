//! `ufetch secrets` : valeurs du trousseau et secrets d'équipe. Aucune valeur
//! n'est jamais affichée ni acceptée en argument.

use std::collections::BTreeMap;
use std::io::{IsTerminal, Read, Write};
use std::path::Path;

use serde::Serialize;
use uf_core::CoreError;
use uf_core::secrets::{KeyringStore, SecretStore, secret_key};
use uf_core::team;
use uf_core::variables::{self, EnvironmentEntry};
use uf_store::storage::{FsStorage, Storage};

use crate::Stop;
use crate::args::{RecipientsAction, SecretArgs, SecretsAction};
use crate::session::{self, from_env};
use crate::ui::{Tone, Ui};

struct Place {
    storage: FsStorage,
    id: String,
    keyring: KeyringStore,
}

impl Place {
    fn open(collection: &str) -> Result<Self, CoreError> {
        let root = session::root(collection, &session::collections()?)?;
        Ok(Self {
            id: session::collection_id(&root)?,
            storage: FsStorage::new(root),
            keyring: KeyringStore::new(),
        })
    }

    /// Environnement demandé, sinon l'environnement actif.
    fn environment(&self, wanted: Option<&str>) -> Result<EnvironmentEntry, CoreError> {
        let wanted = match wanted {
            Some(wanted) => wanted.to_owned(),
            None => variables::state(&self.storage, &self.id, &[], &self.keyring)?
                .active
                .ok_or_else(|| CoreError::new("cli-environment-missing"))?,
        };
        variables::environment_entries(&self.storage)
            .into_iter()
            .find(|entry| entry.env.id == wanted || entry.env.name == wanted)
            .ok_or_else(|| CoreError::new("environment-unknown").arg("id", wanted))
    }
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Row {
    environment: String,
    name: String,
    defined: bool,
}

/// Valeur lue dans une variable d'environnement, ou sur l'entrée standard.
fn read_value(variable: Option<&str>, ui: &Ui, name: &str) -> Result<String, CoreError> {
    if let Some(variable) = variable {
        return from_env(variable);
    }
    if std::io::stdin().is_terminal() {
        // Rien ne masquerait la saisie : l'indiquer avant de lire.
        eprintln!("{}", ui.text("secret-prompt", &[("name", name)]));
    }
    let mut text = String::new();
    std::io::stdin()
        .read_to_string(&mut text)
        .map_err(|error| super::io_error("stdin".as_ref(), &error))?;
    let value = text.trim_end_matches(['\n', '\r']);
    if value.is_empty() {
        return Err(CoreError::new("cli-secret-empty").arg("name", name));
    }
    Ok(value.to_owned())
}

fn target(at: &SecretArgs, name: &str) -> Result<(Place, EnvironmentEntry), CoreError> {
    let place = Place::open(&at.collection)?;
    let entry = place.environment(at.environment.as_deref())?;
    // Une variable non déclarée secrète ne lirait jamais cette valeur.
    if !entry
        .env
        .variables
        .iter()
        .any(|v| v.name == name && v.secret)
    {
        return Err(CoreError::new("cli-secret-undeclared")
            .arg("name", name)
            .arg("file", entry.path.as_str()));
    }
    Ok((place, entry))
}

pub fn secrets(ui: &Ui, action: &SecretsAction) -> Result<(), Stop> {
    match action {
        SecretsAction::List(at) => {
            let place = Place::open(&at.collection)?;
            let state = variables::state(&place.storage, &place.id, &[], &place.keyring)?;
            let wanted = at.environment.as_deref();
            let wanted = wanted
                .map(|wanted| place.environment(Some(wanted)))
                .transpose()?
                .map(|entry| entry.env.id);
            let rows: Vec<Row> = state
                .environments
                .into_iter()
                .filter(|env| wanted.as_ref().is_none_or(|id| *id == env.id))
                .flat_map(|env| {
                    let name = env.name;
                    let secret = env.variables.into_iter().filter(|v| v.secret);
                    secret.map(move |v| Row {
                        environment: name.clone(),
                        name: v.name,
                        defined: v.defined,
                    })
                })
                .collect();
            ui.data(&rows);
            for row in &rows {
                let (tone, mark) = if row.defined {
                    (Tone::Good, "✓")
                } else {
                    (Tone::Bad, "✗")
                };
                let mark = ui.paint(tone, mark);
                ui.line(&format!("{mark} {}  {}", row.name, row.environment));
            }
            if rows.is_empty() {
                ui.note(&ui.text("secrets-empty", &[]));
            }
        }
        SecretsAction::Set {
            name,
            at,
            from_env,
            team,
        } => {
            let (place, entry) = target(at, name)?;
            let value = read_value(from_env.as_deref(), ui, name)?;
            if *team {
                let (storage, keyring) = (&place.storage, &place.keyring);
                team::set_team_secret(storage, keyring, &entry.path, name, Some(&value))?;
            } else {
                let key = secret_key(&place.id, &entry.env.id, name);
                place.keyring.set(&key, &value)?;
            }
            said(ui, "secret-set", name, &entry);
        }
        SecretsAction::Delete { name, at, team } => {
            let place = Place::open(&at.collection)?;
            let entry = place.environment(at.environment.as_deref())?;
            if *team {
                let (storage, keyring) = (&place.storage, &place.keyring);
                team::set_team_secret(storage, keyring, &entry.path, name, None)?;
            } else {
                let key = secret_key(&place.id, &entry.env.id, name);
                place.keyring.delete(&key)?;
            }
            said(ui, "secret-deleted", name, &entry);
        }
        SecretsAction::Edit { environment, at } => {
            let place = Place::open(&at.collection)?;
            let entry = place.environment(Some(environment))?;
            let count = edit_team_map(&place.storage, &place.keyring, &entry, &mut |path| {
                super::manage::edit(path)
            })?;
            let environment = entry.env.name.as_str();
            ui.data(&serde_json::json!({ "environment": environment, "secrets": count }));
            ui.line(&ui.text(
                "secret-edited",
                &[("environment", environment), ("count", &count.to_string())],
            ));
        }
        SecretsAction::Recipients(action) => recipients(ui, action)?,
    }
    Ok(())
}

/// Édition de la table claire dans un fichier temporaire privé, supprimé au retour.
/// Le contenu n'est ni affiché, ni passé en argument, ni journalisé.
fn edit_team_map(
    storage: &dyn Storage,
    secrets: &dyn SecretStore,
    entry: &EnvironmentEntry,
    open: &mut dyn FnMut(&Path) -> Result<(), CoreError>,
) -> Result<usize, CoreError> {
    if team::recipient_keys(&team::manifest(storage)?).is_empty() {
        return Err(CoreError::new("secret-team-no-recipient"));
    }
    let current = team::read_team_map(storage, &entry.path, secrets)?.unwrap_or_default();
    let mut file = tempfile::Builder::new()
        .prefix("ufetch-team-")
        .suffix(".yaml")
        .tempfile()
        .map_err(|error| super::io_error(Path::new("temp"), &error))?;
    file.write_all(team::encode_map(&current).as_bytes())
        .map_err(|error| super::io_error(Path::new("temp"), &error))?;
    file.flush()
        .map_err(|error| super::io_error(Path::new("temp"), &error))?;
    let path = file.into_temp_path();
    open(path.as_ref())?;
    let path: &Path = path.as_ref();
    let text = std::fs::read_to_string(path).map_err(|error| super::io_error(path, &error))?;
    // Un fichier vidé ou réduit à des commentaires retire toute la table.
    let wanted = match team::decode_map(text.as_bytes()) {
        Ok(map) => map,
        Err(error) if error.code == "yaml-empty" => BTreeMap::new(),
        Err(error) => return Err(error),
    };
    for (name, value) in &wanted {
        let declared = entry
            .env
            .variables
            .iter()
            .any(|variable| variable.name == *name && variable.secret);
        if !declared {
            return Err(CoreError::new("cli-secret-undeclared")
                .arg("name", name.as_str())
                .arg("file", entry.path.as_str()));
        }
        if value.is_empty() {
            return Err(CoreError::new("cli-secret-empty").arg("name", name.as_str()));
        }
    }
    team::replace_team_map(storage, &entry.path, &wanted)?;
    Ok(wanted.len())
}

fn said(ui: &Ui, id: &str, name: &str, entry: &EnvironmentEntry) {
    let environment = entry.env.name.as_str();
    ui.line(&ui.text(id, &[("name", name), ("environment", environment)]));
    ui.data(&serde_json::json!({ "name": name, "environment": environment }));
}

fn recipients(ui: &Ui, action: &RecipientsAction) -> Result<(), CoreError> {
    let place = match action {
        RecipientsAction::List(at)
        | RecipientsAction::Add { at, .. }
        | RecipientsAction::Remove { at, .. } => Place::open(&at.collection)?,
    };
    match action {
        RecipientsAction::List(_) => {}
        RecipientsAction::Add {
            name, public_key, ..
        } => team::add_recipient(&place.storage, &place.keyring, name, public_key)?,
        RecipientsAction::Remove { public_key, .. } => {
            team::remove_recipient(&place.storage, &place.keyring, public_key)?;
        }
    }
    let state = team::state(&place.storage, &place.keyring)?;
    ui.data(&state);
    ui.line(&ui.text("public-key", &[("key", &state.public_key)]));
    for recipient in &state.recipients {
        ui.line(&format!("  {}  {}", recipient.name, recipient.public_key));
    }
    Ok(())
}
