//! Snapshot de réponse commité (plan 27) : `<requête>.snapshots/<nom>.yaml`.

use crate::collection::KeyValue;
use crate::record;

record! {
    /// Tolérance numérique sur une valeur JSONPath (`abs` et/ou `rel`).
    pub struct Tolerance {
        req path: String = "path",
        opt abs: Option<f64> = "abs",
        opt rel: Option<f64> = "rel",
    }
}

record! {
    /// Réponse gelée dans un snapshot.
    pub struct SnapshotResponse {
        req status: u16 = "status",
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
        opt body: Option<String> = "body",
    }
}

record! {
    /// Référence de réponse d'une requête (plan 27).
    pub struct Snapshot {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        req response: SnapshotResponse = "response",
        #[schemars(default)]
        list ignore: Vec<String> = "ignore",
        #[schemars(default)]
        list tolerance: Vec<Tolerance> = "tolerance",
    }
}
