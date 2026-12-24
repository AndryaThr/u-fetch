//! Règles de mock local (plan 55) : `mocks/*.mock.yaml`.
//!
//! Une règle associe une requête (`match`) à une réponse (`respond`) ou à un
//! serveur temps réel (`realtime`). Les champs inconnus sont conservés, comme
//! pour tous les fichiers de la collection.

use crate::collection::KeyValue;
use crate::{record, string_enum};

record! {
    /// Correspondance d'une règle HTTP : tout ce qui est donné doit correspondre.
    pub struct MockMatch {
        /// Méthode HTTP attendue ; absente : n'importe laquelle.
        opt method: Option<String> = "method",
        /// Chemin attendu, avec paramètres `:id` ou `{id}` ; absent : n'importe lequel.
        opt path: Option<String> = "path",
        /// Paramètres de requête attendus (nom, valeur).
        #[schemars(default)]
        list query: Vec<KeyValue> = "query",
        /// En-têtes attendus (nom, valeur).
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
        /// Expression JSONPath sur le corps JSON : vraie si elle sélectionne une valeur.
        opt body: Option<String> = "body",
    }
}

record! {
    /// Réponse servie par une règle : un exemple nommé et/ou un statut, des en-têtes
    /// et un corps gabarit (`{{request.body.$.name}}`, `{{$randomFullName}}`…).
    pub struct MockRespond {
        /// Nom de l'exemple à servir (celui d'un fichier `.examples` ou d'une spec).
        opt example: Option<String> = "example",
        opt status: Option<u16> = "status",
        #[schemars(default)]
        list headers: Vec<KeyValue> = "headers",
        /// Corps gabarit ; absent : celui de l'exemple ou la réponse générée.
        opt body: Option<String> = "body",
    }
}

record! {
    /// Perturbations d'un service mock.
    pub struct MockChaos {
        /// Latence fixe (ms), cumulée avec la plage aléatoire.
        opt delay_ms: Option<u32> = "delayMs",
        opt delay_min_ms: Option<u32> = "delayMinMs",
        opt delay_max_ms: Option<u32> = "delayMaxMs",
        /// Part des requêtes en erreur, entre 0 et 1.
        opt error_rate: Option<f64> = "errorRate",
        /// Statut d'une erreur simulée ; 500 par défaut.
        opt error_status: Option<u16> = "errorStatus",
        /// Part des requêtes où la connexion est coupée sans réponse complète.
        opt drop_rate: Option<f64> = "dropRate",
    }
}

string_enum! {
    /// Protocole du serveur temps réel simulé.
    pub enum MockProtocol {
        Ws = "ws",
        Sse = "sse",
        Sio = "sio",
    }
}

record! {
    /// Ce qui déclenche une réponse temps réel dans un message reçu.
    pub struct MockMessageMatch {
        /// Expression JSONPath sur le message JSON : vraie si elle sélectionne une valeur.
        opt jsonpath: Option<String> = "jsonpath",
        /// Expression régulière cherchée dans le texte du message.
        opt regex: Option<String> = "regex",
        /// Nom de l'événement (SSE, Socket.IO) attendu.
        opt event: Option<String> = "event",
    }
}

record! {
    /// Message renvoyé par un serveur temps réel.
    pub struct MockMessageReply {
        /// Texte envoyé ; un message JSON est envoyé tel quel.
        opt text: Option<String> = "text",
        /// Nom de l'événement (Socket.IO, SSE) ; absent : message simple.
        opt event: Option<String> = "event",
    }
}

record! {
    /// Règle « message reçu qui correspond → réponse après délai ».
    pub struct MockReply {
        opt matched: Option<MockMessageMatch> = "match",
        opt respond: Option<MockMessageReply> = "respond",
        /// Délai avant la réponse (ms) ; 0 par défaut.
        opt delay_ms: Option<u32> = "delayMs",
    }
}

record! {
    /// Émission périodique d'un serveur temps réel.
    pub struct MockTicker {
        req interval_ms: u32 = "intervalMs",
        /// Texte émis ; un corps gabarit (faker, requête) est rendu à chaque émission.
        req text: String = "text",
        /// Nom de l'événement (Socket.IO, SSE) ; absent : message simple.
        opt event: Option<String> = "event",
        /// Nombre d'émissions ; absent : sans fin.
        opt count: Option<u32> = "count",
    }
}

record! {
    /// Rejeu d'une session temps réel archivée (plan 41) au rythme d'origine.
    pub struct MockReplay {
        /// Identifiant de la session dans `.ufetch/local.db`.
        req session: u64 = "session",
        /// Multiplicateur de vitesse ; 1 par défaut, 2 : deux fois plus vite.
        opt speed: Option<f64> = "speed",
    }
}

record! {
    /// Pannes d'un serveur temps réel.
    pub struct MockFaults {
        /// Coupe la connexion après ce nombre de messages reçus.
        opt disconnect_after: Option<u32> = "disconnectAfter",
        /// Code de fermeture propre (1000 par défaut) ; absent : coupure brute.
        opt close_code: Option<u16> = "closeCode",
        /// Latence ajoutée à chaque réponse (ms).
        opt latency_ms: Option<u32> = "latencyMs",
    }
}

record! {
    /// Serveur temps réel simulé : un chemin WebSocket, SSE ou Socket.IO.
    pub struct MockRealtime {
        req path: String = "path",
        def(MockProtocol::Ws) protocol: MockProtocol = "protocol",
        /// Réponses aux messages reçus, dans l'ordre des règles.
        #[schemars(default)]
        list replies: Vec<MockReply> = "replies",
        /// Émissions périodiques.
        #[schemars(default)]
        list tickers: Vec<MockTicker> = "tickers",
        opt replay: Option<MockReplay> = "replay",
        opt faults: Option<MockFaults> = "faults",
        /// Message envoyé dès l'ouverture, avant tout le reste.
        opt welcome: Option<String> = "welcome",
    }
}

record! {
    /// Règle de mock : `mocks/*.mock.yaml`.
    pub struct MockRule {
        req format: u32 = "format",
        req id: String = "id",
        req name: String = "name",
        opt order: Option<String> = "order",
        opt matched: Option<MockMatch> = "match",
        opt respond: Option<MockRespond> = "respond",
        /// Latence fixe avant la réponse (ms), cumulée avec `chaos`.
        opt delay_ms: Option<u32> = "delayMs",
        opt chaos: Option<MockChaos> = "chaos",
        /// Décrit un serveur temps réel (WebSocket, SSE, Socket.IO) au lieu d'une réponse HTTP.
        opt realtime: Option<MockRealtime> = "realtime",
    }
}
