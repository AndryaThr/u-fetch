# 55 : Serveur de mock

> Un mock local servi depuis les exemples ou la spec : HTTP, GraphQL, SOAP et temps réel (WebSocket, SSE, Socket.IO). Corps dynamiques, latence et erreurs, enregistrer puis rejouer.

**Phase :** P4 · **Dépend de :** [17](17-visualiseur-reponse.md) (exemples), [41](41-moteur-temps-reel.md), [53](53-openapi-spec.md)

## HTTP
- Sources : **exemples** enregistrés (`*.examples/`) et **spec** OpenAPI (réponses générées depuis les schémas).
- **Règles de correspondance** : méthode, chemin, params, headers, body (JSONPath) ; exemple choisi par header `X-Mock-Example` ou par règle.
- **Corps dynamiques** : faker, données reprises de la requête (gabarits).
- **Chaos** : latence, taux d'erreurs, coupures.
- **Enregistrer puis rejouer** : proxy devant une API réelle, les réponses deviennent des exemples.
- `hyper` + `axum` (crate `uf-mock`) ; `ufetch mock` ; écoute sur `127.0.0.1` par défaut.

## GraphQL et SOAP
- GraphQL : réponses générées depuis le schéma (valeurs par type), surchargeables par les exemples.
- SOAP : réponses depuis le WSDL et les exemples, y compris des Faults simulés.

## Temps réel
- **Règles** : « quand un message correspond à (JSONPath, regex) → répondre (gabarit), avec un délai ».
- **Émissions périodiques** (horloge, ticker, faker).
- **Rejeu d'une session enregistrée**, au rythme d'origine ou accéléré.
- Pannes : déconnexion après N messages, code de fermeture choisi, latence.

## Backend de test
Comportements de référence que le mode « enregistrer puis rejouer » doit reproduire ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Plus de 20 000 req/s en local sur la machine de référence (`oha`).
- [ ] Une session enregistrée contre le backend, rejouée par le mock, donne les mêmes résultats de tests.
- [ ] Une session WebSocket enregistrée est rejouée par le mock avec son rythme.
