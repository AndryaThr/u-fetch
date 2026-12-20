# 41 : WebSocket

> Requêtes WebSocket complètes sur le moteur du plan [40](40-moteur-temps-reel.md) : handshake visible, messages enregistrés, ping/pong, reconnexion, compression. Mode STOMP en lot P4.

**Phase :** P3 + lot P4 (STOMP) · **Dépend de :** [40](40-moteur-temps-reel.md)

## Format
```yaml
# collection/temps-reel/chat.ws.yaml
format: 1
id: 01JFT0WS00000000000000000A
name: Chat
url: "{{wsUrl}}/chat"                  # ws:// ou wss://
params:
  - { name: room, value: "{{room}}" }
headers:
  - { name: Authorization, value: "Bearer {{authToken}}" }
subprotocols: [chat.v2, chat.v1]       # ordre de préférence ; le protocole retenu est affiché
settings:
  connectTimeoutMs: 10000
  pingIntervalMs: 30000                # keepalive, 0 = désactivé
  reconnect: { enabled: true, maxAttempts: 5, backoffMs: 1000, factor: 2 }
  compression: true                    # permessage-deflate
  maxMessageBytes: 16777216
messages:                              # messages enregistrés, envoyés en un clic
  - name: rejoindre
    type: json                         # text | json | xml | binary
    content: |
      { "type": "join", "room": "{{room}}", "id": "{{$guid}}" }
  - { name: trame-binaire, type: binary, src: ./fixtures/frame.bin }
onOpen:                                # envoyés à l'ouverture et à chaque reconnexion
  - message: rejoindre
correlation: { request: $.id, response: $.replyTo }
scripts:
  onMessage: |
    const msg = uf.rt.message.json();
    if (msg.type === "welcome") pm.variables.set("sessionId", msg.session);
```

## Fonctions
| Fonction | Détail |
|---|---|
| Connexion | ws/wss, headers et query de handshake, toutes les auth HTTP, cookies, sous-protocoles, proxy HTTP/SOCKS, mTLS |
| **Vue du handshake** | Requête et réponse d'upgrade, timings DNS/TCP/TLS/upgrade. **Upgrade refusé** : statut et body d'erreur affichés (401, 403, 426…) |
| Composition | Texte, JSON (validation, formatage), XML, binaire (hex, base64, fichier) ; variables ; bibliothèque de messages ; raccourci d'envoi |
| Fermeture | Code et raison envoyés ; code reçu **avec sa signification** (1000 à 1015, plages 4000+) |
| Ping/pong | Ping manuel, keepalive, **RTT** mesuré |
| Reconnexion | Backoff, renvoi des `onOpen`, séparateur dans le journal |
| Compression | permessage-deflate, tailles compressée et décompressée |
| Connexions multiples | Sessions simultanées et indépendantes |
| Import/export | Requêtes WebSocket d'Insomnia, Postman, Bruno (selon leurs exports) ; `.http` JetBrains (`WEBSOCKET`) |

**Spike au début du plan :** `tokio-tungstenite` + rustls, prise en charge de permessage-deflate ; sinon extension implémentée ou crate alternative. WebSocket sur HTTP/2 (RFC 8441) : à évaluer selon les bibliothèques.

## Lot P4 : STOMP
Mode assisté : trames CONNECT, SUBSCRIBE, SEND, ACK, abonnements listés (Spring, RabbitMQ Web-STOMP).

## Backend de test
`/ws/echo`, `/ws/ticker`, sous-protocoles, `/ws/auth` (refus 401 avec body), `/ws/jsonrpc`, `/ws/close?code=`, `/ws/flaky`, `/ws/binary`, `/ws/large`, `/ws/flood?rate=`, compression ; lot P4 : broker STOMP ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Un upgrade refusé affiche le statut et le body d'erreur HTTP.
- [ ] La reconnexion sur `/ws/flaky` rejoue les messages `onOpen`.
- [ ] `/ws/large` (messages fragmentés) et `/ws/binary` sont reçus intacts.
- [ ] Lot P4 : abonnement et envoi STOMP contre le broker de test.
