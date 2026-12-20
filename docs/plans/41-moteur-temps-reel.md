# 41 : Moteur de session temps réel

**Phase** P3 · **Statut** à faire · **Dépend de** 13, 26, 31 · **Utilisé par** 42, 43, 44, 45 (subscriptions), 48 (MQTT sur WS)

## But
Socle commun WebSocket/SSE/Socket.IO : session (connexion → ouverte → fermée/reconnexion), journal de messages, corrélation, scripts par événement, étapes d'automatisation, import/export communs. Chaque protocole n'est qu'un adaptateur ; un seul composant UI (journal).

## À construire

### Cœur (`crates/uf-exec/src/realtime/`)
- `trait Adapter { async fn connect(&self, req: ResolvedRealtimeRequest, tx: EventTx) -> Result<Box<dyn Connection>, CoreError>; }`, `trait Connection { async fn send(&mut self, msg: OutMessage); async fn close(&mut self, code, reason); }`.
- Le handshake reprend tous les paramètres HTTP (URL, query, headers, auth, cookies du jar, TLS, certificat client, proxy, timeouts) via les mêmes fonctions que le plan 13.
- `Session { id, state, log: RingBuffer<Event>, stats }` ; `Event { seq, dir: Sent | Received | System, at, delta_prev, size, kind /*text, binary, ping, pong, close, event:<nom>*/, payload }`.
- Envoi vers l'UI : **lots de 16 ms** par Channel (le Channel plafonne à ≈ 48 000 msg/s, plan 02) ; tampon circulaire en mémoire (taille paramétrable) ; archivage asynchrone dans `.ufetch/local.db` (`rt_sessions`, `rt_messages`), sans perte.
- Corrélation : `correlation: { request: <JSONPath>, response: <JSONPath> }` → paires avec latence, requêtes sans réponse après timeout, réponses orphelines. Mode JSON-RPC 2.0 : `id` auto-incrémenté, corrélation automatique, erreurs affichées.
- Scripts par événement (`onOpen`, `onMessage`, `onClose`, `onEvent:<nom>`) sur le pool du plan 26 ; API `uf.rt` : `message` (contenu, `json()`, `event`, `args`), `send()`, `emit(event, ...args)` (promesse résolue par l'ack), `close(code, reason)`, `expect(prédicat, { timeoutMs })`, `expectReply(msg, { timeoutMs })` ; `pm.test` et `pm.variables` disponibles.
- Snapshots de séquences de messages (chemins ignorés), avec le mécanisme du plan 27.
- Historique : chaque session enregistrée ; rouvrir, comparer (diff de séquences), rejouer.
- Sécurité : taille max des messages ; binaire jamais interprété ; aucun HTML de message rendu ; secrets masqués ; reconnexions plafonnées.

### Automatisations (plan 31)
- Étapes `ws:`, `sse:`, `sio:` (intégrées ou par référence) avec `actions: [send | emit | expect { predicate, timeoutMs } | wait { ms | messages | until } | close]` et extractions sur les messages reçus.
- Connexion nommée `connection: chat` ouverte d'une étape à l'autre (des étapes HTTP s'intercalent).
- Timeouts : `connectTimeoutMs`, timeout de chaque `expect`, `maxDurationMs`. Messages collectés → sorties fichier (plan 33).
- `ufetch run` : messages `onOpen` + scripts jusqu'à une condition de fin (`durationMs`, nombre de messages, `expect`).

### UI (`packages/ui/src/realtime/`, chargé à la demande)
Journal virtualisé : sens, horodatages absolu/relatif/écart, taille, type ; détail JSON/XML formaté et en arbre, hex, base64, copie ; épingler ; diff de deux messages ; filtres (sens, type, événement, texte, regex, JSONPath) ; statistiques (msg/s, octets/s, latence) ; pause, effacement, recherche. Export JSONL, CSV, HAR (`_webSocketMessages`).

### Import / export communs (`uf-convert`)
- HAR avec `_webSocketMessages` → requête + messages enregistrés.
- AsyncAPI 2.x/3.x (import) : canaux → requêtes, messages → messages enregistrés, schémas → validation. Export : plan 53.
- Yaak (import).
- Génération de code (plan 23) : JS (WebSocket, EventSource, socket.io-client), Python (websockets, httpx-sse, python-socketio), Go, Java, C#, `websocat`/`wscat`, `curl -N`.
- À vérifier au moment de l'implémentation : ce que les exports Postman v2.1, Insomnia et Bruno contiennent pour WebSocket et Socket.IO.

## Banc
`realtime/flood_100k` : 100 000 messages de `/ws/flood` ; mesurer fps de l'UI (E2E), RSS constante, nombre de messages archivés = envoyés.

## Critères d'acceptation
- [ ] 100 000 messages reçus à haut débit : UI à 60 fps, mémoire constante, aucune perte dans l'archive (banc).
- [ ] Une automatisation ouvre une connexion nommée, exécute deux requêtes HTTP pendant l'écoute, puis vérifie qu'un message attendu arrive avant son timeout.
- [ ] Corrélation JSON-RPC : paires affichées avec latence ; requête sans réponse signalée après timeout.
- [ ] Une session capturée dans Chrome (HAR) s'importe et se rejoue.
- [ ] Le code temps réel de l'UI n'est chargé qu'à la première utilisation.
