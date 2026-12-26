//! Pas de moteur JavaScript dans le navigateur : la version web réduite n'exécute pas
//! les scripts (plan 83).

use std::sync::Arc;

use crate::{ScriptDiagnostic, ScriptHost, ScriptJob, ScriptResult};

#[derive(Debug)]
pub struct ScriptPool;

impl ScriptPool {
    pub fn new(_: Option<usize>) -> Self {
        Self
    }

    pub fn threads(&self) -> usize {
        0
    }

    pub fn run(&self, _: ScriptJob, _: Arc<dyn ScriptHost>) -> ScriptResult {
        ScriptResult::unavailable()
    }
}

pub fn lint(_: &str) -> Vec<ScriptDiagnostic> {
    Vec::new()
}
