# 41 : Moteur de session temps réel

**Phase** P3 · **Statut** fait (Windows ; Linux à vérifier ; débit de l'interface : plan 65) · **Dépend de** 13, 26, 31 · **Utilisé par** 42, 43, 44, 45 (subscriptions), 48 (MQTT sur WS)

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
- [ ] 100 000 messages reçus à haut débit : UI à 30 fps, mémoire bornée, aucune perte dans l'archive (banc). *Archive sans perte et tampon borné vérifiés (20 000 messages, `a_flood_is_archived_without_loss`) ; fps et RSS à mesurer au plan 65.*
- [x] Une automatisation ouvre une connexion nommée, exécute deux requêtes HTTP pendant l'écoute, puis vérifie qu'un message attendu arrive avant son timeout.
- [x] Corrélation JSON-RPC : paires affichées avec latence ; requête sans réponse signalée après timeout.
- [x] Une session capturée dans Chrome (HAR) s'importe et se rejoue.
- [x] Le code temps réel de l'UI n'est chargé qu'à la première utilisation.

## Réalisé
- `uf-exec/src/realtime/` : moteur sur un fil Tokio, `Adapter` par protocole, `Session` (tampon circulaire, lots de 16 ms, reconnexion plafonnée), `net.rs` (TCP, TLS rustls, mTLS, proxies HTTP et SOCKS) partagé par les protocoles suivants.
- `uf-core/src/realtime.rs` : session ouverte depuis un fichier (mêmes variables, auth, cookies et héritage qu'un envoi HTTP), corrélation, scripts `uf.rt`, archive `rt_sessions` / `rt_messages` (migration 11), comparaison, rejeu, export JSONL, CSV et HAR.
- Automatisations : étapes `ws`, `sse`, `sio` avec `actions`, connexions nommées ; `ufetch send` et `ufetch run` avec `--duration` et `--messages`.
- UI `packages/ui/src/realtime/`, chargée à la première utilisation (contrôlé par `cargo xtask check`).
- Imports : HAR `_webSocketMessages` (les messages envoyés repartent à l'ouverture), AsyncAPI 2.x et 3.x (canaux WebSocket, HTTP et MQTT, contrat gardé dans `specs/`), Yaak, WebSocket / Socket.IO / gRPC d'Insomnia v4 et v5, WebSocket et gRPC de Bruno, `WEBSOCKET` et `GRPC` des fichiers `.http`.
- Code généré (`uf-convert/src/codegen/live.rs`) : 7 cibles WebSocket, 6 SSE, 2 Socket.IO.

## Décisions et écarts
- `expect` des automatisations est déclaratif (`event`, `path`, `equals`, `contains`, `pattern`) au lieu d'un prédicat JavaScript ; les scripts gardent `uf.rt.expect(prédicat)`.
- Pas de filtre JSONPath dans le journal de l'UI (texte et expression régulière) ; `uf.output` n'est pas collecté dans les scripts d'une session.
- Les sessions sont dans leurs propres tables, pas dans l'historique HTTP.
- Les schémas AsyncAPI servent aux exemples de messages ; ils ne valident pas les messages reçus (plan 54).
- Les exports vers d'autres outils laissent de côté les requêtes temps réel et le disent au rapport. Les collections Postman v2.1 n'en contiennent pas.
- Code généré exécuté contre le backend : JavaScript (WebSocket, fetch), Java, C#, curl. Python et socket.io-client : syntaxe seulement. Go, websocat et wscat : non exécutés (outils absents du poste). Les messages binaires n'y figurent pas.
