# 32 : Automatisations : pagination, sorties fichier, reprise

> Parcourir automatiquement toutes les pages d'une API, cumuler les résultats et les écrire **dans un fichier** (JSON, JSONL, CSV, brut), à mémoire constante, avec reprise après interruption.

**Phase :** P2 · **Dépend de :** [30](30-automatisations-etapes.md), [31](31-automatisations-boucles.md)

## 1. Pagination (`paginate`)
| Type | Paramètres | Page suivante |
|---|---|---|
| `page` | `param`, `start` (1), `step` (1) | `page + step` |
| `offset` | `param`, `limitParam`, `limit` | `offset + limit` |
| `cursor` | `param` + `nextFrom` (extracteur, ex. `$.meta.next_cursor`) | Curseur de la réponse précédente |
| `link-header` | — | `rel="next"` du header `Link` (RFC 8288) |
| `next-url` | `nextFrom` (URL complète) | URL extraite |
| `relay` (GraphQL, avec le plan 44) | `connection` (ex. `$.data.products`), `variable` (`after`) | `pageInfo.endCursor` tant que `hasNextPage` |

SOAP (avec le plan 45) : `page` ou `cursor` avec un extracteur `xpath` et injection dans l'enveloppe.

**Arrêt :** `stopWhen` (évalué après chaque page) ; implicite si curseur ou lien suivant absent, ou page plus courte que `limit` ; `maxPages` obligatoire si aucun arrêt n'est garanti (le validateur le signale).

**Variables :** `{{steps.<id>.page.body}}`, `{{steps.<id>.page.number}}`, `{{steps.<id>.collected}}`. Cumul par `collect` (JSONPath des éléments de chaque page).

## 2. Sorties (`outputs`)
Déclarées à la fin de l'automatisation, ou **sur une étape** (écrites à chaque exécution de l'étape, donc à chaque itération).

| Champ | Valeurs |
|---|---|
| `from` | `steps.<id>.collected`, `steps.<id>.body`, `steps.<id>.<extrait>`, ou `all` (rapport complet) |
| `file` | Relatif à la collection ou absolu ; variables autorisées (`exports/produits-{{$isoDate}}.csv`) |
| `format` | `json`, `jsonl`, `csv` (colonnes déduites ou listées, séparateur, en-têtes, champs imbriqués aplatis `a.b`), `raw` (body tel quel : binaire, PDF) |
| `mode` | `overwrite`, `append`, `timestamped` |
| `perPage` | Un fichier par page en plus ou à la place du cumul |

- Écriture **en flux** page par page pour `jsonl` et `csv` (des millions de lignes sans tout charger) ; `json` passe par un fichier temporaire renommé à la fin ; écriture atomique sauf `append`.
- Dossier cible créé s'il manque. `exports/` est ignoré par le `.gitignore` généré ; si une sortie va ailleurs dans la collection, l'UI propose de l'ignorer aussi.
- Champs `secret` **exclus** des sorties, sauf `includeSecrets: true`.

## 3. Reprise
- L'état de pagination (dernière page réussie, curseur) est enregistré dans `.ufetch/local.db`.
- Après une interruption (timeout global, coupure, Ctrl+C), « Reprendre » / `--resume` repart de la page suivante en mode `append`.

## 4. CLI
`--output <fichier>` remplace le fichier de la première sortie (format déduit de l'extension) ; `--resume`.

## Backend de test
Pagination sous les 5 formes (`/products` page, `/products/offset`, `/products/cursor`, header `Link`, `links.next`), catalogue jusqu'à 2 millions de produits ; panne 401 ciblée en page 37 ([04](04-backend-de-test.md)).

## Critères d'acceptation
- [ ] Le cas de référence (plan 30) tourne de bout en bout avec les 5 types de pagination, un 401 en page 37 (login relancé, reprise en page 37) et des 429 avec `Retry-After`.
- [ ] Export de 1 million d'éléments en `jsonl` et `csv` à mémoire constante (< +50 Mo).
- [ ] Interrompre puis relancer avec `--resume` produit exactement le même fichier qu'une exécution sans interruption.
- [ ] L'export vers Postman du cas de référence s'exécute sous Newman avec les mêmes requêtes émises (hors écriture de fichier).
