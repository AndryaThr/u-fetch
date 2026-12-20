# 32 : Automatisations : boucles et groupes

> Répéter une étape ou un groupe d'étapes : pour chaque élément d'une liste, N fois, tant que, jusqu'à.

**Phase :** P2 · **Dépend de :** [31](31-automatisations-etapes.md)

## Types de boucles
| Type | Syntaxe | Exemple |
|---|---|---|
| Sur une liste | `forEach: <liste>` + `as: <nom>` | Pour chaque catégorie, id ou ligne d'un CSV |
| N fois | `times: 10` | Créer 10 commandes de test |
| Tant que | `while: "<expression>"` | Tant qu'il reste du stock |
| Jusqu'à | `until: "<expression>"` | Attendre la fin d'un traitement asynchrone (attente active) |

**Sources de `forEach`** : sortie d'une étape (`"{{steps.categories.collected}}"`, `"{{steps.search.body.$.results[*].id}}"`) ; paramètre (`"{{inputs.ids}}"`, JSON ou valeurs séparées par des virgules) ; liste écrite (`[fr, en, de]`) ; fichier de données (`file: data/clients.csv` ou `.json`, une ligne = un objet).

## Variables dans la boucle
| Variable | Contenu |
|---|---|
| `{{loop.<as>}}` | Élément courant (`{{loop.client.email}}`) |
| `{{loop.index}}` | Index, à partir de 0 |
| `{{loop.count}}` | Nombre total, si connu |
| `{{loop.parent.<as>}}` | Élément de la boucle englobante |

## Réglages
| Réglage | Effet |
|---|---|
| `delayMs` | Délai entre deux itérations ; s'applique entre deux requêtes successives, y compris dans un groupe |
| `maxIterations` | Garde-fou, **obligatoire** pour `while` et `until` |
| `breakWhen` | Sortie anticipée |
| `onError` | `stop`, `skip` (itération suivante), `retry` |
| `collect` | Cumule l'extrait de chaque itération dans `steps.<id>.collected` ; détail dans `steps.<id>.iterations[n]` |
| `concurrency` | Itérations en parallèle : plan [58](58-flows.md). Jusque-là, séquentiel |

- Une boucle peut contenir une étape paginée (pour chaque catégorie, toutes les pages).
- Les groupes s'imbriquent (pour chaque client : créer une commande, la payer, vérifier son statut).
- Sorties d'un groupe accessibles via `steps.<groupe>.iterations[n].<étape>.<extrait>`.
- Attente active : `loop: { until: "{{ steps.job.body.$.state == 'done' }}", delayMs: 5000, maxIterations: 60 }`.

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
```
L'UI ajoute un onglet « Boucle » à l'éditeur d'étape ; la chronologie affiche l'itération courante.

## Backend de test
`/categories`, filtre `?category=`, `/jobs` (202 + `Location`, états pending → running → done/failed) ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] `forEach` (sortie, CSV, entrée), `times`, `while`, `until`, groupes imbriqués et pagination dans une boucle donnent le nombre attendu de requêtes et d'éléments, avec les bons délais.
- [ ] Une boucle `while` ou `until` sans `maxIterations` est refusée à la validation.
- [ ] L'attente active sur `/jobs` s'arrête à `done` et échoue proprement à `maxIterations`.
