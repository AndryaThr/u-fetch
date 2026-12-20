# 41 : Moteur de session temps réel

> Le socle commun de WebSocket, SSE et Socket.IO (plans 42 à 44) : sessions, journal de messages, corrélation, scripts par événement, intégration aux automatisations et au runner. Les subscriptions GraphQL et MQTT sur WebSocket le réutilisent.

**Phase :** P3 · **Dépend de :** [13](13-editeur-requete-http.md), [26](26-scripts-pm.md), [31](31-automatisations-etapes.md)

## 1. Principe
- **Une requête temps réel est une requête HTTP enrichie** : le handshake a tous les paramètres HTTP (URL, query, headers, auth dont OAuth 2 et cookies du jar, TLS, certificat client, proxy, timeouts), plus la partie propre au protocole.
- **Un seul moteur** (`uf-exec::realtime`) : une *session* a un cycle de vie (connexion → ouverte → fermée ou en reconnexion), un journal d'événements et une API de script. Chaque protocole n'est qu'un adaptateur.
- **Un seul composant UI** : le journal de messages.

## 2. Journal de messages
| Fonction | Détail |
|---|---|
| Affichage | Liste virtualisée : sens (envoyé / reçu / système), horodatage absolu, relatif et **écart avec le précédent**, taille, type (texte, binaire, ping, pong, close, nom d'événement) |
| Détail | JSON ou XML formaté et en arbre, hex et base64, copie ; épingler ; **diff entre deux messages** |
| Filtres | Sens, type, événement, texte, regex, **JSONPath** |
| Statistiques | Messages et octets par seconde, totaux, latence de corrélation |
| Contrôle | Pause du défilement, effacement, recherche |
| Sessions | Chaque connexion est enregistrée dans l'historique ; rouvrir, comparer (diff de séquences, chemins ignorables), rejouer |
| Export | JSONL, CSV, HAR avec `_webSocketMessages` |
| Performance | Événements **regroupés par lot de 16 ms** vers l'UI (Channel) ; tampon circulaire en mémoire, archivage asynchrone dans SQLite |

## 3. Corrélation requête/réponse
- Règle `correlation.request` / `correlation.response` (JSONPath) : chaque réponse est reliée au message envoyé qui porte le même identifiant. Le journal affiche les **paires** avec leur **latence**, signale les requêtes sans réponse (après timeout) et les réponses orphelines.
- **Mode JSON-RPC 2.0** : formulaire `method` + `params`, `id` auto-incrémenté, corrélation automatique, erreurs JSON-RPC affichées.
- Les latences alimentent statistiques, assertions et moteur de charge.

## 4. Scripts et tests
- Scripts par événement : `onOpen`, `onMessage`, `onClose`, `onEvent:<nom>`.
- API `uf.rt` : `message` (contenu, `json()`, `event`, `args`), `send()`, `emit(event, ...args)` (promesse résolue par l'ack), `close(code, reason)`, `expect(prédicat, { timeoutMs })`, `expectReply(msg, { timeoutMs })`. `pm.test` et `pm.variables` disponibles.
- **Snapshots** de séquences de messages (avec chemins ignorés).

## 5. Automatisations, runner, CLI
- Étapes `ws:`, `sse:`, `sio:` (intégrées ou par référence) avec des **actions** : `send` / `emit`, `expect` (prédicat + timeout), `wait` (durée, nombre de messages ou condition), `close`. Extractions sur les messages reçus.
- **Connexion nommée** (`connection: chat`) ouverte d'une étape à l'autre : on intercale des requêtes HTTP pendant qu'une session écoute.
- Timeouts : `connectTimeoutMs`, timeout de chaque `expect`, `maxDurationMs`. Messages collectés écrits dans un fichier (JSONL, CSV).
- `ufetch run` joue les messages `onOpen` et les scripts jusqu'à une condition de fin (`durationMs`, nombre de messages, `expect` satisfait).

## 6. Import/export communs
- HAR avec `_webSocketMessages` (DevTools Chrome) : une session de navigateur devient une requête avec ses messages enregistrés.
- AsyncAPI 2.x/3.x (import) : canaux → requêtes ; messages → messages enregistrés ; schémas → validation. Export : plan 53.
- Yaak (import).
- Génération de code : JS (WebSocket, EventSource, socket.io-client), Python (websockets, httpx-sse, python-socketio), Go, Java, C#, `websocat`/`wscat`, `curl -N`.

> **À vérifier :** les exports Postman (v2.1), Insomnia et Bruno contiennent-ils les requêtes WebSocket et Socket.IO ? Prise en charge selon ce que chaque outil exporte.

## 7. Sécurité
Taille maximale des messages ; binaire jamais interprété ; aucun HTML de message rendu ; secrets masqués dans le journal, l'historique et les exports ; reconnexions plafonnées.

## Critères d'acceptation
- [ ] 100 000 messages reçus à haut débit : UI à 60 fps, mémoire constante, aucune perte dans l'archive (banc).
- [ ] Une automatisation ouvre une connexion nommée, exécute deux requêtes HTTP pendant l'écoute, puis vérifie qu'un message attendu arrive avant son timeout.
- [ ] Corrélation JSON-RPC : paires affichées avec latence ; requête sans réponse signalée après timeout.
- [ ] Une session capturée dans Chrome (HAR) s'importe et se rejoue.
- [ ] Le code temps réel de l'UI n'est chargé qu'à la première utilisation.
