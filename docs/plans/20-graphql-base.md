# 20 : GraphQL de base

**Phase** P1 · **Statut** partiel (backend de test et aides corps/query seulement) · **Dépend de** 13, 14 · **Suite** 45

## But
Type de requête GraphQL guidé par le schéma : requêtes, mutations, variables vérifiées, autocomplétion, erreurs reliées à leur position. Une requête GraphQL = une requête HTTP enrichie (URL, headers, auth héritée, réglages, scripts, tests, exemples).

## Format disque `*.gql.yaml`
Champs de `.req.yaml` (sans `body`) + :
```yaml
format: 1
id: 01JFS0GQL0000000000000000A
name: Produits (GraphQL)
url: "{{baseUrl}}/graphql"
schema: specs/catalogue.graphql   # facultatif ; sinon introspection à la demande
transport: post                   # post | get  (ws | sse | multipart : plan 45)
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
- `record!` `GraphqlRequest` + `Kind::Graphql` (`.gql.yaml`), corpus canonique, schéma.
- Le type de body « GraphQL » de l'éditeur HTTP convertit la requête en `.gql.yaml` (une seule représentation).
- Schéma = fichier SDL de la collection (`specs/*.graphql`), lié par `schema:`.

## À construire

### Cœur (`crates/uf-exec/src/graphql.rs`)
- `apollo-parser` + `apollo-compiler` : parsing, validation de la requête contre le schéma, liste des opérations (choix par `operationName`), fragments.
- Introspection : requête standard envoyée avec l'URL, les headers et l'auth de la requête ; conversion du résultat en SDL ; `save_schema(collection, path)` dans `specs/`.
- Vérification des variables JSON contre les types (champs manquants, types, non-null) ; `{{variables}}` rendues avant vérification.
- Envoi : POST `{"query","variables","operationName"}` (Content-Type JSON) ou GET (query string), via le moteur HTTP du plan 13.
- Réponse : séparer `data` et `errors` ; relier `errors[].locations` à la requête, exposer `path` ; signaler les réponses partielles.
- Commandes : `graphql_schema(request_id) -> String /*SDL*/` (fichier ou introspection), `graphql_validate(request_id, query, variables) -> Vec<Diagnostic>`, `graphql_save_schema`.

### UI
- `packages/ui/src/graphql/` chargé à la demande (`lazy(() => import(...))`) : CodeMirror + `cm6-graphql` (coloration, autocomplétion champs/arguments/énumérations, validation en direct, doc au survol, aller à la définition, alerte `@deprecated`). Le schéma passe une fois à l'UI puis reste en cache.
- Éditeur de variables JSON avec diagnostics du cœur.
- Réponse : onglets `data` / `errors`, clic sur une erreur → position dans la requête.

### Import
Postman/Insomnia/Bruno (body GraphQL ou requête dédiée) → `.gql.yaml` : au plan 22. Schéma SDL ou introspection JSON importable.

## Backend de test (`tests/server/src/routes/graphql.js`)
`POST/GET /graphql` sur un schéma catalogue (produits paginés relay, catégories, mutation `createProduct`, énumérations, un champ `@deprecated`), erreurs partielles, introspection protégée (Bearer). Implémentation sans dépendance si possible (petit exécuteur) ; sinon paquet `graphql` (seule dépendance autorisée pour ce protocole). Tests `node:test`.

## Tests
- Validation : requête invalide → diagnostic avec position.
- Erreur serveur → position et chemin corrects.
- Bundle : le code GraphQL est dans un chunk séparé (vérifier `dist/assets` : `cm6-graphql` absent du chunk principal).

## Critères d'acceptation
- [ ] Sur le schéma du backend de test, l'autocomplétion propose champs, arguments et énumérations ; une requête invalide est soulignée avant l'envoi.
- [ ] Une erreur GraphQL s'affiche à sa position dans la requête.
- [ ] Le code GraphQL de l'UI n'est chargé qu'à la première requête GraphQL (analyse du bundle).
## Écarts (début d'implémentation)
- Backend de test `tests/server/src/routes/graphql.js` : POST/GET `/graphql`, produits paginés (`first`, `after`), catégories, mutation `createProduct`, erreur partielle (`data` + `errors` avec locations/path), introspection protégée par Bearer (`test-graphql-admin`). Tests node associés.
- `uf-core::graphql` : `parse_variables` (objet JSON ou vide), `body` (POST `{query, variables, operationName}`) et `query_string` (GET encodé). Tests unitaires.
- Non fait : type disque `.gql.yaml`/`Kind::Graphql`/schéma, `apollo-parser`/`apollo-compiler`, validation contre un schéma SDL, introspection réelle, conversion des erreurs vers la position de la requête, UI + chargement paresseux `cm6-graphql`, éditeur de variables, import GraphQL, autocomplétion et le critère de bundle séparé.
- Modèle `uf_model::collection::GraphqlRequest` ajouté (`GraphqlBody`, `GraphqlTransport`, champs URL/schema/transport/operationName/graphql/headers/auth/scripts/settings/docs) et schema généré `schemas/graphql.schema.json`. Pas encore de `Kind::Graphql`/`.gql.yaml` dans uf-store, de lecture/écriture par l'arbre ni de conversion de brouillon HTTP.
- `Kind::Graphql` et `Item::Graphql` ajoutés dans `uf-store` (lecture/écriture `.gql.yaml`, index, création, renommage, suppression, duplication, ordre) ; `EntryKind::Graphql` généré pour l'UI ; corpus canonique `collection/products.gql.yaml` vérifié à l'octet. L'ouverture dans l'éditeur, la validation et l'introspection ne sont pas encore branchées.
