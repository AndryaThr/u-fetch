# 45 : GraphQL avancé

> Explorateur et constructeur visuel, subscriptions, upload, persisted queries, batching, `@defer`/`@stream`, et l'intégration complète de GraphQL dans les automatisations.

**Phase :** P3 · **Dépend de :** [20](20-graphql-base.md), [41](41-moteur-temps-reel.md), [33](33-automatisations-pagination-sorties.md)

## Fonctions
| Fonction | Détail |
|---|---|
| Explorateur de schéma | Navigation dans les types, recherche, documentation, implémentations et unions |
| Constructeur visuel | Cocher les champs, comme GraphiQL Explorer, synchronisé dans les deux sens avec le texte |
| Subscriptions | `graphql-ws`, `subscriptions-transport-ws` (ancien), `graphql-sse` ; journal en direct (moteur du plan 41) |
| Envoi de fichiers | GraphQL multipart request spec (`Upload`) |
| Persisted queries | APQ (empreinte SHA-256, renvoi automatique si inconnue du serveur) |
| Batching | Plusieurs opérations dans un tableau JSON |
| `@defer` / `@stream` | Réponses incrémentales (multipart mixed) affichées au fil de l'eau |
| `transport` | `post`, `get`, `ws`, `sse`, `multipart` |

## Tests et scripts
- `uf.graphql.data(path)`, `uf.graphql.errors()`, `pm.expect(uf.graphql.errors()).to.be.empty`.
- Validation facultative de chaque réponse contre le schéma (types et nullabilité).

## Automatisations
- Étapes `graphql:` ou référence à un `.gql.yaml` ; injection dans les **variables GraphQL** (`variables: { after: "{{steps.p.cursor}}" }`).
- Pagination **`relay`** native (plan 33).

## Import/export
Altair GraphQL Client (import) ; export du schéma en SDL ; `.http` avec `GRAPHQL` (plan 35).

## Backend de test
Subscriptions (graphql-ws, graphql-sse), upload, APQ, batching, `@defer`, pagination relay ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Les subscriptions reçoivent 10 000 messages sans dégradation de l'UI.
- [ ] Une automatisation GraphQL avec pagination relay tourne de bout en bout contre le backend.
- [ ] Le constructeur visuel et le texte restent synchronisés dans les deux sens.
