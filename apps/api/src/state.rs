//! État partagé du serveur.

use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use rusqlite::Connection;
use tokio::sync::Semaphore;

use crate::config::Config;
use crate::db;
use crate::error::{ApiError, ApiResult};
use crate::limits::{Limits, Logins, Seen};
use crate::measure::Visitors;

/// Durée de vie d'un défi, en secondes.
pub const CHALLENGE_LIFE: i64 = 600;
/// Un même visiteur qui reprend un fichier dans ce délai ne compte qu'une fois.
const DOWNLOAD_REPEAT: i64 = 3_600;

type Clock = dyn Fn() -> i64 + Send + Sync;

pub struct Site {
    pub config: Config,
    db: Mutex<Connection>,
    clock: Box<Clock>,
    pub limits: Mutex<Limits>,
    pub logins: Mutex<Logins>,
    pub challenges: Mutex<Seen<String>>,
    pub downloads: Mutex<Seen<u64>>,
    pub visitors: Mutex<Visitors>,
    /// Un seul calcul Argon2 à la fois : une série de connexions n'occupe qu'un cœur.
    pub hashing: Semaphore,
    /// Demandes traitées en même temps.
    pub running: Semaphore,
}

impl std::fmt::Debug for Site {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Site")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

pub type Shared = Arc<Site>;

pub fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn system_clock() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs().cast_signed())
}

impl Site {
    pub fn open(config: Config) -> Result<Shared, String> {
        Self::with_clock(config, Box::new(system_clock))
    }

    pub fn with_clock(config: Config, clock: Box<Clock>) -> Result<Shared, String> {
        let conn = db::open(Path::new(&config.data))?;
        Ok(Arc::new(Self {
            config,
            db: Mutex::new(conn),
            clock,
            limits: Mutex::default(),
            logins: Mutex::default(),
            challenges: Mutex::new(Seen::new(CHALLENGE_LIFE)),
            downloads: Mutex::new(Seen::new(DOWNLOAD_REPEAT)),
            visitors: Mutex::default(),
            hashing: Semaphore::new(1),
            running: Semaphore::new(128),
        }))
    }

    pub fn now(&self) -> i64 {
        (self.clock)()
    }

    /// Travaille sur la base hors du fil des demandes, dans une transaction :
    /// une erreur ne laisse rien à moitié écrit.
    pub async fn db<T: Send + 'static>(
        self: &Arc<Self>,
        work: impl FnOnce(&Connection) -> ApiResult<T> + Send + 'static,
    ) -> ApiResult<T> {
        let site = Arc::clone(self);
        tokio::task::spawn_blocking(move || {
            let mut conn = lock(&site.db);
            let transaction = conn.transaction()?;
            let value = work(&transaction)?;
            transaction.commit()?;
            Ok(value)
        })
        .await
        .map_err(ApiError::internal)?
    }
}
