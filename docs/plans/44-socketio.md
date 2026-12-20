# 44 : Socket.IO

> Socket.IO v2, v3 et v4, WebSocket et long-polling, namespaces, émissions à plusieurs arguments, acquittements avec latence. Parser msgpack en lot P4.

**Phase :** P3 + lot P4 (msgpack) · **Dépend de :** [41](41-moteur-temps-reel.md), [42](42-websocket.md)

## Format
```yaml
# collection/temps-reel/jeu.sio.yaml
format: 1
id: 01JFT0SIO0000000000000000A
name: Jeu
url: "{{baseUrl}}"
socketio:
  version: 4                           # 2 | 3 | 4
  path: /socket.io
  namespace: /game
  transports: [websocket, polling]     # ordre de préférence, repli automatique
  auth: { token: "{{authToken}}" }     # payload d'auth du handshake (v4)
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

## Fonctions
| Fonction | Détail |
|---|---|
| Connexion | Versions 2, 3, 4 (Engine.IO 3 et 4), WebSocket et long-polling avec repli, `path`, namespaces, `auth`, query, headers, auth HTTP |
| Émission | Événement et **plusieurs arguments** (JSON, texte, nombre, binaire) ; émissions enregistrées ; variables |
| **Acquittements** | Attente avec timeout ; réponse et **latence** affichées en face de l'émission (corrélation native) |
| Écoute | Événements suivis ou tous (`onAny`) ; filtres par nom |
| Reconnexion | Selon le protocole, avec renvoi des émissions `onOpen` |
| Import/export | Selon les exports d'Insomnia et Postman |

**Spike au début du plan :** `rust_socketio` s'il couvre les versions 2, 3, 4 et les deux transports ; sinon implémentation du protocole Engine.IO / Socket.IO au-dessus de tungstenite et libcurl.

## Lot P4
Parser `socket.io-msgpack-parser`.

## Backend de test
Serveurs Socket.IO v2, v3 et v4 côte à côte : namespaces, acks, événements binaires, payload `auth`, repli en long-polling ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] v2, v3 et v4 : connexion, namespaces, émission avec ack (latence affichée) et repli en long-polling validés contre le backend de test.
- [ ] Un ack non reçu est signalé après son timeout.
