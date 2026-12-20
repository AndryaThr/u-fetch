# 47 : MQTT

> Client MQTT 3.1.1 et 5 : publish/subscribe, QoS, retain, last will.

**Phase :** P3 · **Dépend de :** [40](40-moteur-temps-reel.md)

## Périmètre
- Fichier `*.mqtt.yaml` : broker (TCP, TLS, WebSocket), client id, identifiants, keepalive, session propre, **last will**.
- Abonnements multiples (jokers `+` et `#`), QoS 0/1/2 ; publication avec retain, QoS, propriétés MQTT 5 (user properties, content type, response topic).
- Journal du plan 40 (filtre par topic).
- Étapes `mqtt:` dans les automatisations (publish, expect sur un topic).
- Bibliothèque `rumqttc`.

## Backend de test
Broker MQTT 3.1.1 et 5 (`aedes`) ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Publish/subscribe en QoS 0, 1, 2 contre le broker de test, en 3.1.1 et 5.
- [ ] Le last will est publié quand la connexion est coupée.
