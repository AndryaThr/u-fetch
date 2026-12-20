# 53 : Inférence de schéma et contrôle des contrats

> Déduire un schéma de réponses réelles, valider chaque réponse contre la spec (OpenAPI, schéma GraphQL, XSD) et signaler les écarts au contrat. Diff de schéma GraphQL avec classement des changements.

**Phase :** P4 · **Dépend de :** [26](26-tests-assertions.md), [44](44-graphql-avance.md), [45](45-soap-complet.md), [52](52-openapi-spec.md)

## Périmètre
- **Inférence** : un JSON Schema est déduit d'une ou plusieurs réponses réelles et peut devenir une assertion en un clic.
- **Contrats OpenAPI** : si une spec est liée, chaque réponse est validée contre le schéma de son opération et de son statut ; **écarts** signalés (champ manquant, type différent, statut non documenté). Option : échec de test en CI.
- **XSD** : validation des réponses SOAP, écarts signalés.
- **Schéma GraphQL** : validation des réponses ; **diff de schéma** entre deux environnements, branches ou introspections, avec classement **cassant / dangereux / sûr**.

## Backend de test
Variante `/v2/…` qui s'écarte volontairement de `openapi.json` ; schéma GraphQL v2 avec changements cassants ; réponses SOAP hors XSD ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Chaque écart volontaire de `/v2/…` est détecté, sans faux positif sur `/…`.
- [ ] Le diff des schémas GraphQL v1/v2 classe correctement chaque changement.
- [ ] Un schéma inféré de 10 réponses valide ces 10 réponses.
