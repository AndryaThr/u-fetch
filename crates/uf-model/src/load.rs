//! Tests de charge (plan 62) : `loads/*.load.yaml`.

use crate::record;

record! {
    /// Palier : la cible évolue régulièrement jusqu'à `target` pendant `durationSecs`.
    pub struct LoadStage {
        req duration_secs: f64 = "durationSecs",
        /// Utilisateurs virtuels à la fin du palier, ou requêtes par seconde si
        /// `rate` est donné.
        req target: f64 = "target",
    }
}

record! {
    /// Limites à ne pas franchir : le test échoue sinon.
    pub struct LoadThresholds {
        /// Part d'échecs tolérée, entre 0 et 1 ; 0 par défaut.
        opt max_error_rate: Option<f64> = "maxErrorRate",
        opt max_p50_ms: Option<f64> = "maxP50Ms",
        opt max_p90_ms: Option<f64> = "maxP90Ms",
        opt max_p99_ms: Option<f64> = "maxP99Ms",
        /// Débit minimal, en requêtes par seconde.
        opt min_rps: Option<f64> = "minRps",
    }
}

record! {
    /// Échange d'une connexion WebSocket : un message, puis son accusé.
    pub struct LoadRealtime {
        /// Texte envoyé ; absent : le premier message enregistré de la requête.
        /// `{{loadId}}` y devient un identifiant unique, et l'accusé est alors le
        /// message reçu qui le contient ; sinon, le premier message reçu.
        opt message: Option<String> = "message",
        /// Attente d'un accusé (ms) ; 5 000 par défaut.
        opt ack_timeout_ms: Option<u32> = "ackTimeoutMs",
    }
}

record! {
    /// Test de charge : qui envoie quoi, combien de temps et à quel rythme.
    pub struct LoadTest {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt order: Option<String> = "order",
        /// Requête, dossier ou automatisation (chemin ou identifiant).
        req scenario: String = "scenario",
        /// Environnement de la collection (identifiant ou nom).
        opt environment: Option<String> = "environment",
        /// Utilisateurs virtuels : chacun rejoue le scénario en boucle. Avec
        /// `rate`, nombre maximal de scénarios en cours.
        #[schemars(extend("default" = 1))]
        def(1u32) vus: u32 = "vus",
        /// Paliers ; le premier part de `vus` (ou de `rate`).
        #[schemars(default)]
        list stages: Vec<LoadStage> = "stages",
        /// Durée sans paliers ; 10 s par défaut, sauf si `iterations` est donné.
        opt duration_secs: Option<f64> = "durationSecs",
        /// Nombre total de passages du scénario, tous utilisateurs confondus.
        opt iterations: Option<u64> = "iterations",
        /// Requêtes par seconde voulues : les départs n'attendent pas les réponses.
        opt rate: Option<f64> = "rate",
        /// Threads d'envoi ; un par cœur par défaut.
        opt threads: Option<u32> = "threads",
        opt thresholds: Option<LoadThresholds> = "thresholds",
        opt realtime: Option<LoadRealtime> = "realtime",
    }
}
