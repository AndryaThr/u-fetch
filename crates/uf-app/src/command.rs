//! Commandes de l'application, indépendantes de l'hôte : `#[command]` les
//! décrit, l'hôte les appelle par leur nom avec des arguments JSON.

#![allow(missing_debug_implementations)]

use std::any::{Any, TypeId};
use std::collections::HashMap;
use std::future::Future;
use std::marker::PhantomData;
use std::path::{Path, PathBuf};
use std::pin::Pin;
use std::sync::Arc;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Map, Value};
#[cfg(not(target_os = "wasi"))]
#[doc(hidden)]
pub use specta::Type;
#[cfg(not(target_os = "wasi"))]
use specta::Types;
#[cfg(not(target_os = "wasi"))]
use specta::datatype::DataType;
use uf_core::CoreError;

pub use uf_app_macros::command;

/// Écrit le fichier que l'hôte propose à `save_file`.
pub type WriteFile<'a> = &'a mut dyn FnMut(&Path) -> Result<(), CoreError>;

/// Ce que l'hôte fait pour l'utilisateur : dialogues, fenêtres, navigateur.
pub trait Host: Send + Sync {
    /// Fait choisir un fichier ; `extensions` vide : tous.
    fn pick_file(&self, label: &str, extensions: &[&str]) -> Option<PathBuf>;
    fn pick_folder(&self) -> Option<PathBuf>;
    /// Fait choisir où enregistrer `name`, puis `write` l'écrit. Rend
    /// l'emplacement à montrer, `None` si l'utilisateur annule.
    fn save_file(&self, name: &str, write: WriteFile<'_>) -> Result<Option<String>, CoreError>;
    /// Ouvre une fenêtre de l'application sur `page`.
    fn open_window(&self, page: &str) -> Result<(), CoreError>;
    /// Ouvre une adresse dans le navigateur de l'utilisateur.
    fn open_url(&self, url: &str) -> Result<(), String>;
    /// Adresse où l'hôte reçoit lui-même le retour d'une connexion OAuth ; `None` :
    /// le cœur l'attend sur un port local.
    fn sign_in_address(&self) -> Option<String> {
        None
    }
    /// Ouvre la page de connexion et rend les paramètres de son retour.
    fn sign_in(&self, _url: &str) -> Option<String> {
        None
    }
}

type States = HashMap<TypeId, Box<dyn Any + Send + Sync>>;

/// L'application vue par une commande : ses états et l'hôte qui l'appelle.
#[derive(Clone)]
pub struct App {
    states: Arc<States>,
    host: Arc<dyn Host>,
}

/// État de l'application, reçu en argument par une commande.
pub type State<'a, T> = &'a T;

/// États de l'application, réunis au démarrage.
#[derive(Default)]
pub struct AppBuilder(States);

impl AppBuilder {
    pub fn manage<T: Send + Sync + 'static>(mut self, state: T) -> Self {
        self.0.insert(TypeId::of::<T>(), Box::new(state));
        self
    }

    pub fn build(self, host: Arc<dyn Host>) -> App {
        App {
            states: Arc::new(self.0),
            host,
        }
    }
}

impl App {
    /// Les mêmes états, pour un autre appelant (une page de l'agent).
    pub fn with_host(&self, host: Arc<dyn Host>) -> App {
        App {
            states: self.states.clone(),
            host,
        }
    }

    pub fn host(&self) -> &dyn Host {
        self.host.as_ref()
    }

    /// État enregistré au démarrage ; son absence est une erreur de programmation.
    pub fn state<T: Send + Sync + 'static>(&self) -> State<'_, T> {
        self.states
            .get(&TypeId::of::<T>())
            .and_then(|state| state.downcast_ref())
            .unwrap_or_else(|| panic!("état absent : {}", std::any::type_name::<T>()))
    }
}

/// Reçoit les messages d'un canal, en JSON ; faux quand plus personne n'écoute.
pub type Sink = Arc<dyn Fn(String) -> bool + Send + Sync>;

/// Flux de messages vers l'UI, ouvert par une commande.
pub struct Channel<T> {
    sink: Sink,
    message: PhantomData<fn(T)>,
}

impl<T> Clone for Channel<T> {
    fn clone(&self) -> Self {
        Self::new(self.sink.clone())
    }
}

/// L'UI n'écoute plus ce canal.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Closed;

impl<T> Channel<T> {
    pub fn new(sink: Sink) -> Self {
        Self {
            sink,
            message: PhantomData,
        }
    }
}

impl<T: Serialize> Channel<T> {
    pub fn send(&self, message: T) -> Result<(), Closed> {
        let text = serde_json::to_string(&message).map_err(|_| Closed)?;
        if (self.sink)(text) {
            Ok(())
        } else {
            Err(Closed)
        }
    }
}

/// Ouvre le canal que désigne un argument ; l'hôte choisit comment il le désigne.
pub type OpenChannel = Box<dyn Fn(&Value) -> Option<Sink> + Send + Sync>;

/// Arguments d'un appel.
pub struct Args {
    values: Map<String, Value>,
    open: OpenChannel,
}

impl Args {
    pub fn new(values: Map<String, Value>, open: OpenChannel) -> Self {
        Self { values, open }
    }

    fn invalid(name: &str, reason: impl ToString) -> CoreError {
        CoreError::new("command-argument-invalid")
            .arg("name", name)
            .arg("reason", reason.to_string())
    }

    #[doc(hidden)]
    pub fn value<T: DeserializeOwned>(&mut self, name: &str) -> Result<T, CoreError> {
        // Absent vaut `null` : c'est ce qu'envoie JavaScript pour `undefined`.
        let value = self.values.remove(name).unwrap_or(Value::Null);
        serde_json::from_value(value).map_err(|e| Self::invalid(name, e))
    }

    #[doc(hidden)]
    pub fn channel<T>(&mut self, name: &str) -> Result<Channel<T>, CoreError> {
        let value = self.values.remove(name).unwrap_or(Value::Null);
        (self.open)(&value)
            .map(Channel::new)
            .ok_or_else(|| Self::invalid(name, "not a channel"))
    }
}

/// Argument d'une commande, pour les bindings.
#[cfg(not(target_os = "wasi"))]
pub struct Arg {
    pub name: &'static str,
    pub ty: DataType,
    /// L'argument est une fonction qui reçoit des `ty`.
    pub channel: bool,
}

#[cfg(not(target_os = "wasi"))]
impl Arg {
    #[doc(hidden)]
    pub fn value<T: Type>(name: &'static str, types: &mut Types) -> Self {
        Self {
            name,
            ty: T::definition(types),
            channel: false,
        }
    }

    #[doc(hidden)]
    pub fn channel<T: Type>(name: &'static str, types: &mut Types) -> Self {
        Self {
            channel: true,
            ..Self::value::<T>(name, types)
        }
    }
}

/// Réponse d'une commande, déjà en JSON.
pub type Reply = Pin<Box<dyn Future<Output = Result<String, CoreError>> + Send>>;

/// Une commande, produite par `#[command]`.
#[derive(Clone, Copy)]
pub struct Command {
    pub name: &'static str,
    /// Sert aux bindings, générés sur le bureau : 248 signatures de moins à
    /// télécharger dans le navigateur.
    #[cfg(not(target_os = "wasi"))]
    pub types: Signature,
    pub run: fn(App, Args) -> Reply,
}

/// Documentation et types d'une commande.
#[cfg(not(target_os = "wasi"))]
#[derive(Clone, Copy)]
pub struct Signature {
    pub docs: &'static str,
    pub args: fn(&mut Types) -> Vec<Arg>,
    pub result: fn(&mut Types) -> DataType,
    /// Peut échouer, avec une `CoreError`.
    pub fallible: bool,
}

#[doc(hidden)]
pub fn reply<T: Serialize>(value: &T) -> Result<String, CoreError> {
    serde_json::to_string(value).map_err(|e| CoreError::new("unknown").arg("code", e.to_string()))
}

/// Les opérations git et disque ne bloquent pas les fils de l'hôte.
pub async fn blocking<T: Send + 'static>(
    run: impl FnOnce() -> Result<T, CoreError> + Send + 'static,
) -> Result<T, CoreError> {
    tokio::task::spawn_blocking(run)
        .await
        .map_err(|e| CoreError::new("unknown").arg("code", e.to_string()))?
}
