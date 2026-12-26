//! Aucun moteur git : un navigateur ne lance pas de programme, et la version web
//! réduite n'offre pas git (plan 83).

use std::path::Path;
use std::sync::atomic::AtomicBool;

use uf_model::CoreError;

use crate::{Output, Progress};

fn absent<T>() -> Result<T, CoreError> {
    Err(CoreError::new("git-not-found"))
}

pub(crate) fn output(_: &Path, _: &[&str], _: &[u8]) -> Result<Output, CoreError> {
    absent()
}

pub(crate) fn rebase(_: &Path, _: &[&str], _: &Path) -> Result<Output, CoreError> {
    absent()
}

pub(crate) fn clone(
    _: &str,
    _: &Path,
    _: &mut dyn FnMut(Progress),
    _: &AtomicBool,
) -> Result<(), CoreError> {
    absent()
}
