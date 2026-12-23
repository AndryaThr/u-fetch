# 33 : Automatisations : pagination, sorties fichier, reprise

**Phase** P2 · **Statut** fait (export au plan 35) · **Dépend de** 31, 32

## But
Parcourir toutes les pages d'une API, cumuler et écrire dans un fichier (JSON, JSONL, CSV, brut) à mémoire constante ; reprendre après interruption.

## Spécification

### `paginate`
| Type | Paramètres | Page suivante |
|---|---|---|
| `page` | `param`, `start` (1), `step` (1) | `page + step` |
| `offset` | `param`, `limitParam`, `limit` | `offset + limit` |
| `cursor` | `param`, `nextFrom` (extracteur, ex. `$.meta.next_cursor`) | curseur de la réponse précédente |
| `link-header` | — | `rel="next"` du header `Link` (RFC 8288) |
| `next-url` | `nextFrom` (URL complète) | URL extraite |
| `relay` (avec 45) | `connection` (`$.data.products`), `variable` (`after`) | `pageInfo.endCursor` tant que `hasNextPage` |

SOAP (avec 46) : `page`/`cursor` + extracteur `xpath`, injection dans l'enveloppe.
- Arrêt : `stopWhen` (après chaque page) ; implicite si curseur/lien absent ou page plus courte que `limit` ; sinon `maxPages` obligatoire (erreur de validation `automation-pagination-unbounded`).
- Variables : `steps.<id>.page.body`, `steps.<id>.page.number`, `steps.<id>.collected` ; `collect: <JSONPath>` par page.

### `outputs` (fin d'automatisation, ou sur une étape = écrit à chaque exécution/itération)
| Champ | Valeurs |
|---|---|
| `from` | `steps.<id>.collected`, `steps.<id>.body`, `steps.<id>.<extrait>`, `all` (rapport complet) |
| `file` | relatif à la collection ou absolu ; variables autorisées |
| `format` | `json`, `jsonl`, `csv` (colonnes déduites de la 1re page ou listées `columns:`, `separator`, `header`, aplatissement `a.b`), `raw` (binaire, PDF) |
| `mode` | `overwrite`, `append`, `timestamped` |
| `perPage` | un fichier par page, en plus ou à la place du cumul |
| `includeSecrets` | false par défaut : champs `secret` exclus |

- `jsonl`/`csv` écrits en flux page par page ; `json` dans un temporaire renommé à la fin ; écriture atomique sauf `append`. Dossier créé s'il manque. Sortie hors `exports/` dans la collection : l'UI propose de l'ignorer dans `.gitignore`.
- `collected` ne doit pas garder tous les éléments en mémoire quand seule une sortie en flux les consomme : brancher `collect` directement sur l'écrivain (itérateur / canal), garder en mémoire seulement si une expression ou une étape suivante lit `collected`.

### Reprise
- État de pagination (dernière page réussie, curseur, compte d'éléments écrits) dans `.ufetch/local.db` (table `automation_state(run_key, step_id, cursor, page, written)`).
- `--resume` / bouton « Reprendre » : repart de la page suivante, sorties en `append`, même résultat qu'une exécution continue.

### CLI
`--output <fichier>` remplace le fichier de la première sortie (format selon l'extension) ; `--resume`.

## À construire
- Modèle : `Paginate` (enum par type), `Output`. Corpus + schéma.
- `uf-runner/src/paginate.rs` (calcul de la page suivante, arrêt), `uf-runner/src/output/` (écrivains `JsonlWriter`, `CsvWriter` en flux, `JsonWriter`, `RawWriter` ; trait `OutputSink`). L'écriture de fichiers passe par une abstraction (portabilité wasm : `Storage` ou trait d'écriture fourni par `uf-core`).
- Export Postman du cas de référence (plan 22/35) : scripts générés qui paginent avec `setNextRequest`.

## Backend de test (`tests/server/src/routes/catalog.js`)
`/products?page=&size=` (page), `/products/offset?offset=&limit=`, `/products/cursor?cursor=`, `/products/link` (header `Link`), `/products/next` (`links.next`) ; catalogue jusqu'à 2 millions (`PRODUCT_COUNT`) ; 401 ciblé page 37 via `/__admin/faults`. Tests `node:test`.

## Banc
`automation/export_1m_jsonl_rss` et `…_csv_rss` : RSS max du CLI pendant l'export d'1 million d'éléments ; budget +100 Mo (unité octets dans `bench/budgets.json`).

## Critères d'acceptation
- [x] Le cas de référence (plan 31) tourne de bout en bout avec les 5 types de pagination, un 401 en page 37 (login relancé, reprise en page 37) et des 429 avec `Retry-After`.
- [x] Export de 1 million d'éléments en `jsonl` et `csv` à mémoire bornée (< +100 Mo). Mesuré : +6,0 Mo et +6,2 Mo.
- [x] Interrompre puis relancer avec `--resume` produit exactement le même fichier qu'une exécution sans interruption.
- [x] L'export vers Postman du cas de référence s'exécute sous Newman avec les mêmes requêtes émises (hors écriture de fichier). Vérifié pour les 5 types de pagination (`cargo xtask e2e --newman`).

Le troisième critère est vérifié sur le moteur et dans l'app (arrêt en page 11, « Reprendre à la page 12 », 1 234 éléments sans doublon) ; il sera coché avec l'option `--resume` du plan 34.

## Réalisé
- `crates/uf-runner/src/paginate.rs` : page suivante des cinq types, `Link` lu selon la RFC 8288. Une URL suivante sur une autre origine est refusée (`automation-pagination-origin`) : les en-têtes d'authentification partiraient avec.
- Une page en erreur (statut ≥ 400) fait échouer l'étape, sauf si `expect` l'accepte : sinon elle passerait pour la fin de la liste et l'export serait tronqué sans message.
- `collect` avec un filtre (`[?…]`) ne dit pas si la page était pleine : il faut alors `stopWhen` ou `maxPages`.
- `crates/uf-runner/src/output/` : `json`, `jsonl`, `csv`, `raw`. Les lignes partent page par page vers un `.part`, renommé à la fin ; une exécution interrompue ne touche donc pas au fichier précédent.
- `collected` reste en mémoire seulement si un texte de l'automatisation ou un script de l'étape le cite, ou si aucune sortie en flux ne le consomme.
- `crates/uf-core/src/output.rs` : un fichier hors de la collection demande une collection approuvée ; `.git/` et `.ufetch/` sont interdits. L'éditeur propose d'ajouter le dossier à `.gitignore`.
- Reprise : table `automation_state` (un état par automatisation). Les étapes d'avant sont refaites (jeton neuf), puis la page suivante est demandée et la suite s'ajoute aux `.part`. Aucun secret n'est enregistré ; un curseur secret empêche la reprise. Refusée si l'automatisation, les entrées ou l'environnement ont changé (`automation-resume-changed`).
- UI : onglet « Pages et fichiers » d'une étape, fichiers de l'automatisation, pages et fichiers écrits dans la chronologie, « Reprendre à la page N ».
- Serveur : `/products/offset`, `/cursor`, `/link`, `/next`.

## Reste
- `--resume`, `--output` et les bancs `automation/export_1m_*_rss` : faits au plan 34.
- Export Postman avec `setNextRequest`, exécuté sous Newman : fait au plan 35, sans `reauth` ni `retry`.
- `relay` : fait au plan 45. Pagination SOAP (`page`, `cursor`, `collect` en XPath, valeur écrite dans l'enveloppe) : faite au plan 46.
- Pas de reprise pour une pagination dans une boucle, ni si une étape relit `collected`.
