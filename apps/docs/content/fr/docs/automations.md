---
summary: Enchaînez requêtes, conditions, boucles et fichiers dans un dessin. Le résultat est un fichier texte qui s’exécute aussi dans un terminal ou à heure fixe.
badge: desktop
next: scripts.md, cli/schedule.md, load.md
---

# Automatisations

Une automatisation exécute des requêtes dans l’ordre et passe des valeurs de l’une à l’autre : se connecter, lire toutes les pages d’une liste, écrire le résultat dans un fichier. C’est un fichier, `automations/<nom>.auto.yaml`, que vous modifiez dans l’application ou à la main.

```yaml
format: 1
id: 01JFR0AB12CD34EF56GH78JK90
name: Export des produits
steps:
  - id: login
    request: 01JFQ5LOGIN000000000000000
    extract:
      token: { from: body, path: $.access_token, secret: true }
  - id: products
    request: 01JFQ5PRODUCTS0000000000000
    with:
      authToken: "{{steps.login.token}}"
    paginate:
      {
        type: page,
        param: page,
        stopWhen: "{{ empty(steps.products.body.$.items) }}",
        maxPages: 500,
      }
    collect: $.items[*]
    reauth: { onStatus: [401], rerun: login }
outputs:
  - from: steps.products.collected
    file: exports/produits.csv
    format: csv
```

## Étapes

Une étape désigne une requête de la collection (`request`, avec `override` pour en changer une partie), contient sa propre requête (`http`, `graphql`, `soap`, `ws`, `sse`, `sio`, `grpc`, `mqtt`, `mcp`), ou regroupe d’autres étapes (`group`, `branch`, `parallel`).

## Passer une valeur

`extract` lit une valeur dans le corps (JSONPath ou XPath), un en-tête, un cookie, le statut, une expression régulière ou un script. Elle est ensuite disponible sous `{{steps.<étape>.<valeur>}}`. Sont aussi disponibles `{{steps.<étape>.status}}`, `.durationMs`, `.headers.<Nom>` et `.body`.

Une valeur marquée `secret` est masquée dans les rapports, les journaux et l’historique.

## Répéter

- `loop.forEach` parcourt une liste, ou les lignes d’un fichier CSV ou JSON. `times`, `while` et `until` sont les autres formes.
- `paginate` suit les pages d’une liste : `page`, `offset`, `cursor`, `link-header`, `next-url`, ou `relay` pour GraphQL.
- `collect` cumule les éléments de toutes les pages.

## Temps et échecs

- `delayMs`, `delayBeforeMs` et `rateLimit` ralentissent l’exécution.
- `timeoutMs` arrête une requête trop longue.
- `retry` réessaie après un statut comme 429 ou 503, en attendant plus longtemps à chaque fois.
- `onError: continue` poursuit après une étape en échec. Par défaut, l’exécution s’arrête.

## Conditions

`if`, `while`, `until`, `breakWhen` et `stopWhen` prennent une expression entre `{{ }}` : comparaisons, `&&`, `||`, `!`, `len()`, `contains()` et `empty()`.

## L’exécuter

Dans l’application, la chronologie montre chaque étape en direct, et vous pouvez repartir de n’importe laquelle. En ligne de commande :

```bash
ufetch run ./shop/automations/export.auto.yaml -e staging --input pageSize=50
```

Voir [`ufetch run`](cli/run.md), et [`ufetch schedule`](cli/schedule.md) pour l’exécuter à heure fixe. Tous les champs sont dans la [référence du format](format-reference.md#automations-auto-yaml).
