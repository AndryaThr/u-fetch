# 58 : Flows (éditeur visuel des automatisations)

**Phase** P4 · **Statut** fait · **Dépend de** 31, 32, 33

## But
Le même `.auto.yaml` vu comme un graphe, avec branches conditionnelles et étapes parallèles ; toujours textuel, diffable, exécutable par `ufetch run`.

## À construire

### Format (extensions de `uf-model/src/automation.rs`)
```yaml
  - id: choix
    branch:
      - when: "{{ steps.login.status == 200 }}"
        steps: [ … ]
      - else: true
        steps: [ … ]
  - id: enParallele
    parallel:
      - steps: [ … ]        # branche A
      - steps: [ … ]        # branche B
    join: all               # all | any
  - id: parCategorie
    loop: { forEach: "{{…}}", as: c, concurrency: 4 }
    group: { steps: [ … ] }
```
Aucune coordonnée de nœud dans le fichier : la disposition est calculée.

### Moteur (`uf-runner`)
- `branch` : première condition vraie, sinon `else`.
- `parallel` : branches lancées simultanément (tâches tokio), contextes `steps` isolés puis fusionnés à la jonction (conflit de noms d'étapes interdit à la validation) ; `join: all | any`.
- `concurrency` sur les boucles : sémaphore plafonnant les itérations simultanées ; ordre de `collected` = ordre des éléments source.
- Délais (`delayMs`) appliqués par branche.

### UI
- Graphe : nœuds = étapes, groupes, boucles, branches, parallèles ; arêtes = ordre et passage des sorties. Disposition automatique (dagre/ELK en JS, chargé à la demande).
- Bascule liste ↔ graphe sans perte (les deux éditent le même modèle).
- Exécution en direct : état de chaque nœud.

## Tests
- Édition en graphe puis en liste : même fichier (octet pour octet après émission canonique).
- Parallèle : horodatages du backend qui se recouvrent (`/delay/500` dans chaque branche).
- `concurrency: 4` : jamais plus de 4 requêtes simultanées (compteur de requêtes en cours côté backend : `GET /__admin/inflight-max`, à ajouter).

## Critères d'acceptation
- [x] Une automatisation éditée en graphe puis en liste produit le même fichier. — `branches_parallels_and_concurrency_round_trip_byte_for_byte` (uf-core) : brouillon JSON → modèle → fichier canonique, octets identiques ; test UI de bascule liste ↔ graphe sans changement du brouillon.
- [x] Deux branches parallèles s'exécutent réellement en parallèle (horodatages du backend). — `parallel_branches_really_overlap_on_the_server` : deux `/delay/500`, fenêtres `receivedAt`/`durationMs` recouvertes.
- [x] `concurrency: 4` ne dépasse jamais 4 requêtes simultanées. — `concurrency_bounds_simultaneous_requests_and_keeps_source_order` : `GET /__admin/inflight-max` vaut 4 au plus (et l'atteint), `collected` suit l'ordre source.

## Réalisé (notes)

- **Modèle** (`uf-model/src/automation.rs`) : `Step.branch: Option<Vec<Branch>>` (`when` ou `else: true`, puis `steps`), `Step.parallel: Option<Vec<ParallelBranch>>` (`steps`), `Step.join: Option<Join>` (`all` par défaut, `any`), et `Loop.concurrency: Option<u32>`. Aucune coordonnée dans le fichier ; le schéma est régénéré par `cargo xtask gen`.
- **Validation** (`uf-runner/src/validate.rs`) : `when`/`else` exclusifs, un seul `else: true` et en dernier, étapes non vides, `join` réservé au parallèle, champs de requête refusés sur une étape branchée, identifiants uniques dans toutes les branches, références isolées par branche, `concurrency` ≥ 1 pour `forEach`/`times` sans `breakWhen`/`until`. Nouvelles erreurs `automation-*` avec leurs clés `error-*` en/fr/es.
- **Moteur** (`uf-runner/src/automation.rs`) : `branch` = première condition vraie sinon `else`, rien si aucune ; `parallel` = un thread par branche (threads scopés), événements ramenés au thread appelant par canal, contextes `steps`, résultats et fichiers fusionnés à la jonction dans l'ordre des branches ; `join: all` échoue si une branche échoue, `any` réussit si une seule réussit. Le `delayMs` de l'étape s'applique à la jonction, chaque branche hérite du départ de l'étape précédente. `concurrency` = pool de threads plafonné, `collected` et `iterations` réassemblés dans l'ordre des éléments source. `StepExecutor: Sync` (l'hôte uf-core protège sa base locale par un `Mutex`) et `OutputFile: Send`.
- **Export** (`uf-core/src/automation_export.rs`) : les branches sont aplaties avec un avertissement « branch » / « parallel » perdu.
- **UI** (`packages/ui/src/automation/`) : bascule liste ↔ graphe (`FlowGraph.tsx`, `flow.ts`, disposition calculée en TypeScript sans dépendance) ; nœuds étapes, groupes, boucles, branches, parallèles et choix ; flèches d'ordre et de branche ; cliquer un nœud sélectionne la même étape qu'en liste ; état en direct des nœuds (agrégé pour les nœuds structurels). Éditeurs de branches et de parallèles avec ajout, retrait et réordonnancement des étapes imbriquées, choix du `join`, champ `concurrency` dans les boucles, entrées d'ajout au menu. Textes dans les trois `automation.ftl`.
- **Backend de test** : `GET /__admin/inflight-max` rend `{ inflight, max }` (requêtes hors admin en cours et maximum observé) puis remet le maximum à zéro ; comptage dans `server.js`, test `node:test` dans `admin.test.js` ; `/delay/:ms` servait déjà aux tests de délai.
- **Tests** : `cargo test -p uf-runner` (31 tests : validation des branches/parallèles, ordre, `join any`, bornes de la boucle concurrente), 3 tests d'acceptation dans `crates/uf-core/tests/automation.rs`, `node --test test/admin.test.js` (10 tests), `vitest` `src/automation/{model,flow,automation}.test.*` (25 tests), `tsc -p .`.
- **Non couvert / limites** : la reprise de pagination dans une branche parallèle ou une boucle concurrente n'est pas testée ; `delayMs` entre itérations est ignoré quand `concurrency > 1` ; Linux non vérifié.
