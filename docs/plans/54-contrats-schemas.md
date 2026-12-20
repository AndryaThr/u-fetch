# 54 : Inférence de schéma et contrôle des contrats

**Phase** P4 · **Statut** à faire · **Dépend de** 27, 45, 46, 53

## But
Inférer un JSON Schema depuis des réponses réelles ; valider chaque réponse contre la spec liée (OpenAPI, schéma GraphQL, XSD) et signaler les écarts ; diff de schémas GraphQL classé cassant / dangereux / sûr.

## À construire (`crates/uf-convert/src/contract/`, portable)
- Inférence : `infer(samples: &[serde_json::Value]) -> JsonSchema` (types, `required` = présents dans tous les échantillons, `enum` pour les petites cardinalités, formats `date-time`/`uuid`/`email` détectés, tableaux par fusion des éléments). Action « en faire une assertion » (test `pm` + ajv, ou validation native).
- Contrat OpenAPI : après chaque réponse d'une requête liée (`ext.openapi.operationId`), valider statut et body contre le schéma de l'opération (crate `jsonschema`) ; écarts : champ manquant, type différent, statut non documenté, propriété en trop si `additionalProperties: false`. Affichés dans l'onglet Tests ; option `contracts.failOnMismatch` (échec de test en CI).
- XSD : validation des réponses SOAP avec le module du plan 46.
- GraphQL : validation des réponses contre le schéma (plan 45) ; `graphql_schema_diff(a, b) -> Vec<SchemaChange { path, kind, severity: Breaking | Dangerous | Safe }>` (règles de graphql-inspector : type supprimé = cassant, argument requis ajouté = cassant, valeur d'enum ajoutée = dangereux, champ ajouté = sûr…). Sources : deux environnements, branches ou introspections.

## Backend de test
`/v2/…` qui s'écarte volontairement de `openapi.json` (une route par type d'écart) ; schéma GraphQL v2 avec changements cassants (`POST /graphql/v2`) ; réponses SOAP hors XSD (`?invalid=1`).

## Critères d'acceptation
- [ ] Chaque écart volontaire de `/v2/…` est détecté, sans faux positif sur `/…`.
- [ ] Le diff des schémas GraphQL v1/v2 classe correctement chaque changement.
- [ ] Un schéma inféré de 10 réponses valide ces 10 réponses.
