# 20 : GraphQL de base

> GraphQL en type de requête dédié, guidé par le schéma : requêtes et mutations, variables vérifiées, autocomplétion, erreurs reliées à leur position. La suite est le plan [45](45-graphql-avance.md).

**Phase :** P1 · **Dépend de :** [13](13-editeur-requete-http.md), [14](14-variables-environnements.md)

## Principe
- **Une requête GraphQL est une requête HTTP enrichie** : URL, headers, auth héritée, réglages, scripts, tests, exemples, plus sa requête et ses variables. Tout ce qui marche pour HTTP marche pour elle.
- Fichier `*.gql.yaml` : schéma de `.req.yaml` + bloc `graphql:`. Le type de body « GraphQL » de l'éditeur HTTP convertit la requête en `.gql.yaml` (une seule représentation possible).
- **Le schéma est un fichier de la collection** (`specs/*.graphql`, SDL), versionné, utilisable hors ligne. Une requête y est liée par `schema:`.

```yaml
format: 1
id: 01JFS0GQL0000000000000000A
name: Produits (GraphQL)
url: "{{baseUrl}}/graphql"
schema: specs/catalogue.graphql      # facultatif ; sinon introspection à la demande
transport: post                      # post | get (ws | sse | multipart : plan 45)
operationName: Produits
graphql:
  query: |
    query Produits($first: Int!, $after: String) {
      products(first: $first, after: $after) {
        edges { node { id name price } }
        pageInfo { hasNextPage endCursor }
      }
    }
  variables: |
    { "first": 50, "after": null }
```

## Fonctions (P1)
| Fonction | Détail |
|---|---|
| Requêtes et mutations | POST JSON (défaut) ou GET ; plusieurs opérations par document, choix par `operationName` ; fragments |
| Variables | Éditeur JSON **vérifié contre les types du schéma** (champs manquants, types, non-null) ; `{{variables}}` acceptées dans les valeurs |
| Schéma | Introspection (avec l'auth de la requête) ou fichier SDL ; enregistrement dans `specs/` en un clic ; rafraîchissement manuel ou à l'ouverture |
| Éditeur | Coloration, **autocomplétion** des champs, arguments et énumérations, validation en direct, doc au survol, aller à la définition, alerte `@deprecated` |
| Réponse | Vue séparée `data` / `errors` ; chaque erreur reliée à sa position (`locations`) et à son chemin (`path`) ; réponses partielles signalées |

## Choix techniques
- Cœur : `apollo-compiler` + `apollo-parser` (parsing, validation, introspection), pour que le CLI, le runner et le MCP valident aussi.
- Éditeur : `cm6-graphql`, chargé **seulement** à l'ouverture d'une requête GraphQL ; le schéma passe une fois à l'UI puis reste en cache.

## Import/export
Body GraphQL et requêtes GraphQL dédiées de Postman, Insomnia, Bruno → `.gql.yaml` ; schéma SDL ou introspection JSON en import (plan 22).

## Backend de test
`POST/GET /graphql` : requêtes, mutations, variables, erreurs partielles, introspection protégée par l'auth ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Sur le schéma du backend de test, l'autocomplétion propose champs, arguments et énumérations ; une requête invalide est soulignée avant l'envoi.
- [ ] Une erreur GraphQL s'affiche à sa position dans la requête.
- [ ] Le code GraphQL de l'UI n'est chargé qu'à la première requête GraphQL (analyse du bundle).
