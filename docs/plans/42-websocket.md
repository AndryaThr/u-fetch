# 42 : WebSocket

**Phase** P3 + lot P4 (STOMP) · **Statut** P3 fait (Windows ; Linux à vérifier), lot P4 à faire · **Dépend de** 41

## But
Adaptateur WebSocket du moteur temps réel : handshake visible (upgrade refusé compris), messages enregistrés, ping/pong + RTT, reconnexion, compression, sessions multiples. Lot P4 : STOMP.

## Format `*.ws.yaml`
```yaml
format: 1
id: 01JFT0WS00000000000000000A
name: Chat
url: "{{wsUrl}}/chat"                  # ws:// ou wss://
params:
  - { name: room, value: "{{room}}" }
headers:
  - { name: Authorization, value: "Bearer {{authToken}}" }
subprotocols: [chat.v2, chat.v1]       # préférence ; le retenu est affiché
settings:
  connectTimeoutMs: 10000
  pingIntervalMs: 30000                # 0 = désactivé
  reconnect: { enabled: true, maxAttempts: 5, backoffMs: 1000, factor: 2 }
  compression: true                    # permessage-deflate
  maxMessageBytes: 16777216
messages:
  - name: rejoindre
    type: json                         # text | json | xml | binary
    content: |
      { "type": "join", "room": "{{room}}", "id": "{{$guid}}" }
  - { name: trame-binaire, type: binary, src: ./fixtures/frame.bin }
onOpen:                                # à l'ouverture et à chaque reconnexion
  - message: rejoindre
correlation: { request: $.id, response: $.replyTo }
scripts:
  onMessage: |
    const msg = uf.rt.message.json();
    if (msg.type === "welcome") pm.variables.set("sessionId", msg.session);
```
`record!` `WsRequest` (+ `RealtimeMessage`, `ReconnectSettings`, `Correlation` partagés avec 43/44) dans `uf-model`, `Kind::Ws`, corpus, schéma. `auth` et `docs` comme `.req.yaml`.

## À construire
- **Spike en début de plan** : `tokio-tungstenite` + rustls (ou TLS natif), permessage-deflate (feature `deflate` de tungstenite si disponible, sinon crate alternative ou implémentation de l'extension) ; WebSocket sur HTTP/2 (RFC 8441) selon les bibliothèques. Résultat noté dans le plan 74.
- `crates/uf-exec/src/realtime/ws.rs` : `Adapter` du plan 41. Handshake avec headers/query/auth/cookies/sous-protocoles, proxy HTTP/SOCKS, mTLS ; vue du handshake (requête et réponse d'upgrade, timings DNS/TCP/TLS/upgrade) ; **upgrade refusé** : statut + body d'erreur (401, 403, 426…) affichés.
- Fermeture : code et raison ; code reçu avec sa signification (table 1000–1015, plage 4000+ « applicatif ») dans `locales/*/realtime.ftl`.
- Ping manuel, keepalive, RTT mesuré ; reconnexion avec backoff, renvoi des `onOpen`, séparateur dans le journal ; tailles compressée/décompressée ; sessions simultanées.
- Composition : texte, JSON (validation, formatage), XML, binaire (hex, base64, fichier), variables, bibliothèque de messages, raccourci d'envoi.
- Import : requêtes WebSocket d'Insomnia, Postman, Bruno (selon leurs exports) ; `.http` JetBrains (`WEBSOCKET`).

### Lot P4 : STOMP
Mode assisté : trames CONNECT, SUBSCRIBE, SEND, ACK ; abonnements listés (Spring, RabbitMQ Web-STOMP). Champ `stomp:` dans `.ws.yaml`.

## Backend de test (`tests/server/src/routes/ws.js`, paquet `ws` autorisé)
`/ws/echo`, `/ws/ticker`, sous-protocoles, `/ws/auth` (refus 401 avec body), `/ws/jsonrpc`, `/ws/close?code=`, `/ws/flaky` (coupe après N messages), `/ws/binary`, `/ws/large` (messages fragmentés), `/ws/flood?rate=`, compression. Lot P4 : broker STOMP sur WebSocket. Tests `node:test`.

## Critères d'acceptation
- [x] Un upgrade refusé affiche le statut et le body d'erreur HTTP.
- [x] La reconnexion sur `/ws/flaky` rejoue les messages `onOpen`.
- [x] `/ws/large` (messages fragmentés) et `/ws/binary` sont reçus intacts.

### Lot P4 : STOMP
- [x] Lot P4 : abonnement et envoi STOMP contre le broker de test. (Windows ; Linux à vérifier)

## Décisions et écarts
- STOMP (lot P4) : `uf-exec/src/realtime/stomp.rs`, versions 1.0 à 1.2, battements, reçus (temps de réponse), accusés automatiques ou à la main. Champ `stomp:` (`host`, `login`, `passcode`, `heartBeatMs`, `headers`, `subscriptions`) ; un message y gagne `destination` et `headers`. Le broker de test (`/ws/stomp`) est lui-même vérifié par le client officiel `@stomp/stompjs`. Pas de transactions (`BEGIN`/`COMMIT`), pas de génération de code. RabbitMQ et Spring réels : non essayés.
- Spike : `tungstenite` n'a pas `permessage-deflate`. Les trames (RFC 6455) et la compression (RFC 7692) sont écrites dans `uf-exec/src/realtime/frame.rs`, sur `flate2` ; noté au plan 74.
- WebSocket sur HTTP/2 (RFC 8441) n'est pas couvert : la connexion se fait toujours en HTTP/1.1.
- TLS par rustls, y compris sous Windows : les autorités viennent du système, un certificat client du magasin Windows ne s'applique pas.
