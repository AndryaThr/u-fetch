# 45 : GraphQL avancé

**Phase** P3 · **Statut** fait (Windows ; Linux à vérifier) · **Dépend de** 20, 33, 41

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
- [x] Les subscriptions reçoivent 10 000 messages sans dégradation de l'UI. *(moteur vérifié : les 10 000 messages arrivent, dans l'ordre ; le journal est celui du plan 41, dont le débit d'affichage est mesuré au plan 65)*
- [x] Une automatisation GraphQL avec pagination relay tourne de bout en bout contre le backend.
- [x] Le constructeur visuel et le texte restent synchronisés dans les deux sens.

## Réalisé
- `crates/uf-exec/src/incremental.rs` : `multipart/mixed` lu en flux, correctifs `@defer`/`@stream` des deux écritures (par `path`, et `pending`/`id`) fusionnés ; la réponse gardée est le JSON complet.
- `crates/uf-exec/src/realtime/graphql.rs` : `graphql-transport-ws` et l'ancien `graphql-ws` (`subscriptions-transport-ws`). SSE : moteur du plan 43. Une requête `transport: ws` ou `sse` s'ouvre comme une session.
- `crates/uf-core/src/graphql_builder.rs` : lit et modifie le texte avec `apollo-compiler` ; `packages/ui/src/graphql/Builder.tsx` n'écrit jamais de GraphQL lui-même.
- `graphql.files`, `batch`, `persistedQuery`, `validateResponse`, `connectionInit` dans `.gql.yaml` ; étapes `graphql:` et pagination `relay` dans les automatisations.
- `uf.graphql.data(path, operation)` et `uf.graphql.errors()`.
- Import Altair (`.agx`, `.agq`).

## Décisions et écarts
- Le texte de la requête est la seule source du constructeur : un texte qui ne se lit pas désactive les cases au lieu d'être écrasé.
- `validateResponse` demande un schéma de la collection : une introspection à chaque envoi serait un appel réseau non demandé.
- Une subscription n'est pas exportée vers Postman, Insomnia ou `.http`, qui n'ont pas d'écriture pour elle ; elle est signalée comme perdue. Pas de code généré pour le transport WebSocket.
- Scripts d'un fichier Altair non importés, et signalés.
