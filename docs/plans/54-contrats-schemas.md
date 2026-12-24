# 54 : Inférence de schéma et contrôle des contrats

**Phase** P4 · **Statut** fait (Windows ; Linux à vérifier) · **Dépend de** 27, 45, 46, 53

## But
Inférer un JSON Schema depuis des réponses réelles ; valider chaque réponse contre la spec liée (OpenAPI, schéma GraphQL, XSD) et signaler les écarts ; diff de schémas GraphQL classé cassant / dangereux / sûr.

## À construire (`crates/uf-convert/src/contract/`, portable)
- Inférence : `infer(samples: &[serde_json::Value]) -> JsonSchema` (types, `required` = présents dans tous les échantillons, `enum` pour les petites cardinalités, formats `date-time`/`uuid`/`email` détectés, tableaux par fusion des éléments). Action « en faire une assertion » : `expect.schema` (validation native, `jsonschema`).
- Contrat OpenAPI : après chaque réponse d'une requête liée (`ext.openapi.operationId`), valider statut et body contre le schéma de l'opération (crate `jsonschema`) ; écarts : champ manquant, type différent, statut non documenté, propriété en trop si `additionalProperties: false`. Affichés dans l'onglet Tests ; option `contracts.failOnMismatch` (échec de test en CI).
- XSD : validation des réponses SOAP avec le module du plan 46 (`soap.schema`).
- GraphQL : validation des réponses contre le schéma (plan 45) ; `graphql_schema_diff(a, b) -> Vec<SchemaChange { path, kind, severity: Breaking | Dangerous | Safe }>` (type supprimé = cassant, argument requis ajouté = cassant, valeur d'enum ajoutée = dangereux, champ ajouté = sûr…).

## Backend de test
`/v2/…` qui s'écarte volontairement de `openapi.json` (une route par type d'écart) ; schéma GraphQL v2 avec changements cassants (`POST /graphql/v2`) ; réponses SOAP hors XSD (`?invalid=1`).

## Critères d'acceptation
- [x] Chaque écart volontaire de `/v2/…` est détecté, sans faux positif sur `/…`. *(`crates/uf-core/tests/contracts.rs` : `field-missing`, `type`, `status-undocumented`, `property-extra` ; `/health` passe ; Windows ; Linux à vérifier)*
- [x] Le diff des schémas GraphQL v1/v2 classe correctement chaque changement. *(même test, par introspection des deux points GraphQL)*
- [x] Un schéma inféré de 10 réponses valide ces 10 réponses. *(`contract::tests::the_inferred_schema_validates_its_samples`)*

## Réalisé
- `uf-convert::contract` : `infer`, `validate`, `operation`, `operation_for_response`, `against` (OpenAPI $ref résolus) ; `infer` émet `enum` pour 2 à 5 valeurs distinctes.
- `uf-core::contract` : contrôle après réponse (`ResponseCheck`), test `contract` dans l'onglet Tests, ignoré du bilan sauf `contracts.failOnMismatch: true` ; erreurs `contract-spec-missing`, `contract-operation-missing`.
- `expect.schema` (JSON Schema) validé nativement : test `expect.schema`.
- `uf-core::graphql_diff::graphql_schema_diff` : types, champs, arguments, enums, input objects, unions, gravités.
- Modèle : `contracts.failOnMismatch` dans les paramètres et dans `ufetch.yaml > settings`.
- Backend : `/v2/missing`, `/v2/type`, `/v2/status`, `/v2/extra` documentés avec `operationId` ; `/health` a un `operationId` ; `/graphql/v2` (introspection du schéma modifié) ; `POST /soap?invalid=1` (id non entier).
- Reste hors critères : l'action « en faire une assertion » n'a pas encore de bouton dédié dans l'interface (le modèle et le contrôle natif sont prêts).
