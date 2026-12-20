# 48 : MQTT

**Phase** P3 · **Statut** à faire · **Dépend de** 41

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
- [ ] Publish/subscribe en QoS 0, 1, 2 contre le broker de test, en 3.1.1 et 5.
- [ ] Le last will est publié quand la connexion est coupée.

## Piège
Vérifier qu'`aedes` gère MQTT 5 au moment de l'implémentation ; sinon broker alternatif local (ex. conteneur Mosquitto lancé par les tests, ignorés si Docker absent).
