# 44 : Socket.IO

**Phase** P3 + lot P4 (msgpack) · **Statut** P3 fait (Windows ; Linux à vérifier), lot P4 à faire · **Dépend de** 41, 42

## But
Socket.IO v2, v3, v4 (Engine.IO 3 et 4), WebSocket et long-polling avec repli, namespaces, émissions à plusieurs arguments, acquittements avec latence. Lot P4 : parser msgpack.

## Format `*.sio.yaml`
```yaml
format: 1
id: 01JFT0SIO0000000000000000A
name: Jeu
url: "{{baseUrl}}"
socketio:
  version: 4                           # 2 | 3 | 4
  path: /socket.io
  namespace: /game
  transports: [websocket, polling]     # préférence, repli automatique
  auth: { token: "{{authToken}}" }     # payload d'auth (v4)
  listen: [state, player.joined]       # vide = tous (onAny)
emits:
  - name: rejoindre
    event: join
    args:
      - { room: "{{room}}" }
      - "{{playerName}}"
    ack: true
    ackTimeoutMs: 5000
```
`record!` `SioRequest`, `Kind::Sio`, corpus, schéma. Headers, query, auth HTTP comme `.req.yaml`.

## À construire
- **Spike en début de plan** : `rust_socketio` couvre-t-il v2, v3, v4 et les deux transports ? Sinon implémenter Engine.IO (handshake, ping/pong, upgrade polling → websocket, paquets) et Socket.IO (CONNECT, EVENT, ACK, BINARY_EVENT, namespaces) au-dessus de tungstenite (plan 42) et du moteur HTTP (long-polling). Résultat noté dans le plan 74.
- `crates/uf-exec/src/realtime/socketio.rs` : `Adapter` du plan 41 ; émission avec plusieurs arguments (JSON, texte, nombre, binaire) ; ack attendu avec timeout, réponse et **latence** en face de l'émission (corrélation native) ; écoute filtrée ou `onAny` ; reconnexion avec renvoi des émissions `onOpen`.
- Import/export : selon les exports d'Insomnia et Postman.

### Lot P4
Parser `socket.io-msgpack-parser` (crate `rmp-serde`), option `socketio.parser: msgpack`.

## Backend de test (`tests/server/src/routes/socketio.js`)
Serveurs Socket.IO v2, v3, v4 côte à côte (paquets npm `socket.io@2`, `@3`, `@4` sous alias) : namespaces, acks, événements binaires, payload `auth`, repli long-polling (option qui refuse l'upgrade). Lot P4 : parser msgpack. Tests `node:test`.

## Critères d'acceptation
- [x] v2, v3 et v4 : connexion, namespaces, émission avec ack (latence affichée) et repli en long-polling validés contre le backend de test.
- [x] Un ack non reçu est signalé après son timeout.

### Lot P4
- [x] Parser msgpack validé contre le backend de test. *(case ajoutée pour suivre le lot P4 de l'index)*

## Décisions et écarts
- Parser msgpack (lot P4) : `socketio.parser: msgpack`, écrit avec `rmpv` plutôt que `rmp-serde` (une valeur libre, binaires compris, sans type Rust). Validé en v2 et v4, WebSocket et long-polling, contre `socket.io-msgpack-parser` (`/sio-msgpack`).
- Spike : `rust_socketio` ne couvre pas la v2 (Engine.IO 3) ; Engine.IO 3 et 4 et Socket.IO sont écrits dans `uf-exec/src/realtime/socketio.rs`, sur les trames du plan 42 et le moteur HTTP.
- Backend : les paquets npm `socket.io` 2 et 3 ont des vulnérabilités connues. Les protocoles v2 et v3 sont servis par `socket.io` 4 avec `allowEIO3`.
- Import depuis Insomnia ; Postman n'exporte pas ses requêtes Socket.IO en v2.1.
