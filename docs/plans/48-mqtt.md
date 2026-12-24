# 48 : MQTT

**Phase** P3 · **Statut** fait (Windows ; Linux à vérifier) · **Dépend de** 41

## But
Client MQTT 3.1.1 et 5 : publish/subscribe, QoS 0/1/2, retain, last will, propriétés MQTT 5.

## Format `*.mqtt.yaml`
```yaml
format: 1
id: 01JFT0MQTT000000000000000A
name: Capteurs
broker: "mqtts://{{mqttHost}}:8883"    # mqtt:// | mqtts:// | ws:// | wss://
version: 5                             # 3.1.1 | 5
clientId: "uf-{{$guid}}"
username: "{{mqttUser}}"
password: "{{mqttPassword}}"
keepAliveSecs: 30
cleanSession: true
will: { topic: status/uf, payload: offline, qos: 1, retain: true }
subscriptions:
  - { topic: "sensors/+/temp", qos: 1 }
  - { topic: "alerts/#", qos: 2 }
publishes:
  - name: allumer
    topic: devices/42/cmd
    qos: 1
    retain: false
    payload: '{ "on": true }'
    properties: { contentType: application/json, responseTopic: devices/42/ack, user: [ { name: k, value: v } ] }
```
`record!` `MqttRequest`, `Kind::Mqtt`, corpus, schéma.

## À construire
- `crates/uf-exec/src/realtime/mqtt.rs` : `rumqttc` (v4 pour 3.1.1, `v5` pour MQTT 5), transports TCP, TLS, WebSocket ; `Adapter` du plan 41 (journal filtrable par topic, `kind = event:<topic>`).
- Abonnements multiples (jokers `+`, `#`), QoS 0/1/2 ; publication avec retain, QoS, propriétés MQTT 5 ; last will.
- Étapes `mqtt:` dans les automatisations : `publish`, `expect` sur un topic avec timeout.

## Backend de test (`tests/server/src/routes/mqtt.js`)
Broker MQTT 3.1.1 et 5 (`aedes`, + `aedes-server-factory` pour WebSocket), port dédié `MQTT_PORT`. Test du last will : client qui coupe sa socket. Tests `node:test`.

## Critères d'acceptation
- [x] Publish/subscribe en QoS 0, 1, 2 contre le broker de test, en 3.1.1 et 5. *(`crates/uf-exec/tests/mqtt.rs`)*
- [x] Le last will est publié quand la connexion est coupée.

## Piège
Vérifier qu'`aedes` gère MQTT 5 au moment de l'implémentation ; sinon broker alternatif local (ex. conteneur Mosquitto lancé par les tests, ignorés si Docker absent).

## Réalisé
- `crates/uf-exec/src/realtime/mqtt.rs` : MQTT 3.1.1 et 5 sur TCP, TLS et WebSocket ; QoS 0/1/2, retain, last will, propriétés MQTT 5, keep alive ; à la reconnexion, les abonnements sont redemandés ou la session reprise.
- Session du plan 41 : journal, scripts (`onEvent` par topic, jokers compris ; `uf.rt.publish`), archive et rejeu. Le topic est le nom de l'événement ; QoS, retain et propriétés sont dans son détail.
- `onOpen:` : publications envoyées à chaque connexion.
- Automatisations : étapes `mqtt:`, action `publish`, `expect` sur un topic ou un filtre.
- UI : `packages/ui/src/mqtt/` (publications, abonnements pris et quittés à chaud), bouton « Couper » qui fait publier le last will, filtre du journal par topic (`sensors/+/temp`).

## Décisions et écarts
- Client maison au lieu de `rumqttc` : deux clients distincts (v4 et v5) et une connexion propre auraient doublé le TLS et le proxy du plan 41 (ADR 13).
- `aedes` accepte les clients MQTT 5 : pas besoin de Mosquitto. Le WebSocket passe par `ws`, déjà présent, sans `aedes-server-factory`.
- Un code de fermeture autre que 1000 ou 1001 coupe la connexion sans `DISCONNECT`.
- Pas de génération de code pour MQTT.
- UI vérifiée dans jsdom, pas encore dans l'application lancée.
