# 32 : Automatisations : boucles et groupes

**Phase** P2 · **Statut** à faire · **Dépend de** 31

## But
Répéter une étape ou un groupe : pour chaque élément, N fois, tant que, jusqu'à. Groupes imbriqués, pagination dans une boucle, attente active.

## Spécification

| Type | Syntaxe |
|---|---|
| Sur une liste | `loop: { forEach: <liste>, as: <nom> }` |
| N fois | `loop: { times: 10 }` |
| Tant que | `loop: { while: "<expr>", maxIterations: N }` |
| Jusqu'à | `loop: { until: "<expr>", maxIterations: N }` |

Sources de `forEach` : sortie d'étape (`"{{steps.categories.collected}}"`, `"{{steps.search.body.$.results[*].id}}"`) ; entrée (`"{{inputs.ids}}"`, JSON ou liste séparée par des virgules) ; liste écrite (`[fr, en, de]`) ; fichier (`file: data/clients.csv` ou `.json`, une ligne = un objet).

Variables : `{{loop.<as>}}` (élément, ex. `{{loop.client.email}}`), `{{loop.index}}` (depuis 0), `{{loop.count}}` (si connu), `{{loop.parent.<as>}}`.

Réglages : `delayMs` (entre deux itérations, et entre deux requêtes successives d'un groupe), `maxIterations` (**obligatoire** pour `while`/`until`, sinon erreur de validation `automation-loop-unbounded`), `breakWhen`, `onError: stop | skip | retry`, `collect` (cumul dans `steps.<id>.collected`, détail `steps.<id>.iterations[n]`), `concurrency` (plan 58 ; séquentiel jusque-là).

Sorties d'un groupe : `steps.<groupe>.iterations[n].<étape>.<extrait>`.

```yaml
  - id: parCategorie
    loop: { forEach: "{{steps.categories.names}}", as: category, delayMs: 1000, onError: skip }
    group:
      steps:
        - id: produits
          request: 01JFQ5PRODUCTS0000000000000
          with: { authToken: "{{steps.login.token}}", category: "{{loop.category}}" }
          paginate: { type: page, param: page, maxPages: 200,
                      stopWhen: "{{ len(steps.produits.page.body.$.items) == 0 }}" }
          collect: $.items[*]
          outputs:
            - { from: steps.produits.collected, file: "exports/{{loop.category}}.csv", format: csv }

  - id: attendreJob
    request: 01JFQ5JOBSTATUS00000000000
    loop: { until: "{{ steps.attendreJob.body.$.state == 'done' }}", delayMs: 5000, maxIterations: 60 }
```

## À construire
- Modèle (`uf-model/src/automation.rs`) : `Loop` (enum `ForEach { source, as } | Times | While | Until` + réglages), `Step.loop`, `Group`. Corpus + schéma.
- Exécuteur (`uf-runner/src/automation.rs`) : pile de contextes de boucle (`loop`, `loop.parent`), lecture CSV/JSON en flux pour `file:`, `collect` et `iterations`, `breakWhen`, `onError` par itération. Événements avec l'itération courante (`AutoEvent::Iteration { step, index, count }`).
- Validation (`uf-runner/src/validate.rs`) : `maxIterations` requis, ids uniques, références `steps.x` existantes et antérieures.
- UI : onglet « Boucle » de l'éditeur d'étape ; chronologie avec l'itération courante.

## Backend de test (`tests/server/src/routes/catalog.js`)
`GET /categories` (8 catégories), filtre `?category=` sur `/products`, `POST /jobs` → 202 + `Location: /jobs/:id`, `GET /jobs/:id` : `pending` → `running` → `done` (ou `failed` selon un paramètre), durée réglable. Tests `node:test`.

## Tests
- Nombre exact de requêtes (journal) et d'éléments collectés pour : `forEach` (sortie, CSV, entrée), `times`, `while`, `until`, groupes imbriqués, pagination dans une boucle ; délais vérifiés.
- Validation : `while` sans `maxIterations` refusé.
- `/jobs` : arrêt à `done` ; échec propre à `maxIterations`.

## Critères d'acceptation
- [ ] `forEach` (sortie, CSV, entrée), `times`, `while`, `until`, groupes imbriqués et pagination dans une boucle donnent le nombre attendu de requêtes et d'éléments, avec les bons délais.
- [ ] Une boucle `while` ou `until` sans `maxIterations` est refusée à la validation.
- [ ] L'attente active sur `/jobs` s'arrête à `done` et échoue proprement à `maxIterations`.
