# 45 : GraphQL avancé

**Phase** P3 · **Statut** à faire · **Dépend de** 20, 33, 41

## But
Explorateur et constructeur visuel, subscriptions, upload, persisted queries, batching, `@defer`/`@stream`, GraphQL complet dans les automatisations.

## À construire

| Fonction | Implémentation |
|---|---|
| Explorateur de schéma | UI : arbre des types (recherche, doc, implémentations, unions) depuis le SDL en cache (plan 20) |
| Constructeur visuel | UI : cases à cocher façon GraphiQL Explorer ; synchro texte ↔ sélection via le cœur (`graphql_selection_to_query`, `graphql_query_to_selection` avec `apollo-parser`) |
| Subscriptions | `transport: ws` → protocoles `graphql-ws` et `subscriptions-transport-ws` (adaptateur WS du plan 42, sous-protocole) ; `transport: sse` → `graphql-sse` (plan 43) ; journal du plan 41 |
| Upload | `transport: multipart` : GraphQL multipart request spec (`operations`, `map`, fichiers) ; variables de type `Upload` → champs `files:` dans `.gql.yaml` |
| Persisted queries | APQ : `extensions.persistedQuery { version: 1, sha256Hash }`, renvoi de la requête si `PersistedQueryNotFound` |
| Batching | tableau d'opérations dans un seul POST ; réponse en tableau |
| `@defer` / `@stream` | réponses `multipart/mixed` incrémentales parsées en flux et affichées au fil de l'eau |

- `transport` : `post`, `get`, `ws`, `sse`, `multipart` (étendre `GraphqlRequest`, corpus, schéma).
- Scripts : `uf.graphql.data(path)`, `uf.graphql.errors()` ; validation facultative de chaque réponse contre le schéma (types et nullabilité) : `graphql.validateResponse: true`.
- Automatisations : étapes `graphql:` ou référence `.gql.yaml` ; injection dans les variables GraphQL (`variables: { after: "{{steps.p.cursor}}" }`) ; pagination `relay` (plan 33).
- Import/export : Altair (import), schéma en SDL (export), `.http` avec `GRAPHQL` (plan 35).

## Backend de test (`tests/server/src/routes/graphql.js`)
Subscriptions (`graphql-ws` et `graphql-sse`), upload multipart, APQ, batching, `@defer`, pagination relay. Tests `node:test`.

## Critères d'acceptation
- [ ] Les subscriptions reçoivent 10 000 messages sans dégradation de l'UI.
- [ ] Une automatisation GraphQL avec pagination relay tourne de bout en bout contre le backend.
- [ ] Le constructeur visuel et le texte restent synchronisés dans les deux sens.
