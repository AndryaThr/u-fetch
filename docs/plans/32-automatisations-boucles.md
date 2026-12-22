# 32 : Automatisations : boucles et groupes

**Phase** P2 · **Statut** fait (voir « Reste ») · **Dépend de** 31 · **Suite** 33 (`paginate`, `outputs`)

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
- [x] `forEach` (sortie, CSV, entrée), `times`, `while`, `until`, groupes imbriqués et pagination dans une boucle donnent le nombre attendu de requêtes et d'éléments, avec les bons délais.
- [x] Une boucle `while` ou `until` sans `maxIterations` est refusée à la validation.
- [x] L'attente active sur `/jobs` s'arrête à `done` et échoue proprement à `maxIterations`.

« Pagination dans une boucle » est vérifiée avec deux boucles imbriquées (catégories, puis pages) : 1 234 produits en 16 requêtes. La clé `paginate` elle-même arrive au plan 33, qui refera ce test avec elle.

## Réalisé
- `crates/uf-model/src/automation.rs` : `Loop` (un seul de `forEach`, `times`, `while`, `until`), `LoopSource`, `Group`, `Step.collect`. `crates/uf-runner/src/validate.rs` contrôle tout avant l'exécution, références de `with`, `http` et `override` comprises.
- `file:` : chemin relatif à la collection, qui ne peut pas en sortir. Lu en flux (`items.rs`), donc `{{loop.count}}` n'est pas connu. Un tableau JSON peut contenir autre chose que des objets.
- `while` est lu avant chaque itération, `until` et `breakWhen` après. Ces trois conditions peuvent citer l'étape répétée et les étapes du groupe ; une requête, non.
- `maxIterations` atteint : échec (`automation-loop-exhausted`) avec `while` et `until`, simple limite avec `forEach` et `times`.
- `onError` de la boucle : `stop` par défaut ; `skip` passe à l'élément suivant, et l'exécution est comptée en échec à la fin ; `retry` rejoue l'itération une fois, puis arrête la boucle.
- `delayMs` de la boucle : vaut aussi entre les requêtes d'un groupe, sauf si l'étape a le sien. Après la boucle, le délai est celui de l'étape qui la porte.
- `collect` : JSONPath posé sur l'étape qui envoie la requête, pas sur un groupe. Une liste apporte ses éléments.
- `iterations[n]` garde statut, durée, extraits et éléments cumulés, sans les bodies. Une étape ignorée ou en échec ne garde rien de l'itération d'avant.
- Un groupe n'accepte que `if`, `loop`, `delayBeforeMs`, `delayMs` et `onError`. Sans `loop`, il s'exécute une fois.
- Sécurité : une valeur reçue (réponse, fichier) est injectée telle quelle. Avant, un `{{secret}}` contenu dans une réponse était remplacé par sa valeur dans la requête suivante (défaut du plan 31, corrigé dans `uf-vars`).
- Chronologie : itération en cours, rang `[2.1]` de chaque résultat, bilan de la boucle ; 200 lignes affichées, les autres à la demande.

## Reste
- `concurrency` : lu et conservé, sans effet jusqu'au plan 58.
- « Lancer depuis cette étape » : premier niveau seulement, pas dans un groupe.
- Une liste cumulée reste en mémoire, et elle est copiée à chaque envoi d'une requête qui a des scripts (`uf.steps`) : à traiter avec le passage sur disque du plan 33.
