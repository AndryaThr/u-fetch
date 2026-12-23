# 39 : Comparaison de réponses et matrice d'environnements

**Phase** P2 · **Statut** fait (Windows ; Linux et app lancée à vérifier ; gros bodies en flux et comparaison de snapshots git : voir écarts) · **Dépend de** 17, 18, 36

## But
Diff sémantique JSON/XML entre deux réponses ; même requête envoyée en parallèle sur plusieurs environnements, résultats côte à côte.

## À construire

### Diff de réponses (`crates/uf-core/src/response/diff.rs`)
- Sources : deux envois successifs, deux entrées d'historique, deux environnements, deux branches git (exemples ou snapshots).
- JSON : arbre comparé par clés (ordre des clés ignoré), tableaux par index (option : par clé `id`). XML (après plan 46, `quick-xml` sans DTD) : ordre des attributs, formatage et préfixes de namespace ignorés.
- Réutilise le moteur de `Change` du plan 36 (chemins, rendu traduit).
- Chemins ignorés (`$.timestamp`, `$..id`) mémorisés par requête : table `response_diff_ignores(item_id, path)` de `.ufetch/local.db` (local) ; ou dans le snapshot (plan 27) quand il existe.
- Gros bodies : parcours en flux des deux fichiers (tokenizer JSON en flux du plan 17), positions des différences renvoyées par Channel et affichées dans le visualiseur virtuel.
- Commandes : `response_diff(a: ResponseRef, b: ResponseRef, ignores) -> Channel<Change>`.

### Matrice d'environnements
- `matrix_send(request_id, env_ids) -> Vec<ExecId>` : envois lancés en même temps sur le moteur HTTP (multi curl : vraiment parallèles).
- Environnements protégés : confirmation avant (plan 14).
- UI : colonnes par environnement (statut, durée, taille), différences mises en évidence (diff par rapport à la première colonne).

## Tests
- Deux réponses identiques à l'ordre des clés près : aucune différence.
- Chemins ignorés respectés.
- Matrice sur 3 environnements : `receivedAt` du journal du backend dans une fenêtre de quelques ms (pas séquentiels) ; utiliser `/delay/500` pour rendre la différence évidente (durée totale ≈ 500 ms, pas 1 500).

## Critères d'acceptation
- [x] Deux réponses identiques à l'ordre des clés près ne montrent aucune différence.
- [x] Les chemins ignorés sont respectés.
- [x] Matrice sur 3 environnements : envois réellement parallèles (vérifié par les horodatages du backend).

## Réalisé
- `crates/uf-core/src/response/diff.rs` : JSON par clés (ordre ignoré), tableaux par index ou, avec `by_id`, par clé `id` (réordonner ne change rien) ; XML avec `quick-xml` (`NsReader`) : namespaces résolus (préfixes ignorés), attributs triés, formatage ignoré, DTD refusée et entités inconnues refusées (aucune entité externe) ; diff texte sinon. Sortie : `Change` du plan 36 (avant/après, patch multiligne `diffy`), le chemin complet allant dans `path` et `field`.
- Chemins ignorés : JSONPath évalué sur les deux arbres, comme les snapshots (`$['a'][0]`, `$.timestamp`, `$..id`) ; pour XML `/root/item[1]/@id`, `//@id` ou `$..id`. Table `response_diff_ignores(item_id, path)` (migration locale 9), CRUD `LocalDb` (`response_diff_ignores`, `_add`, `_remove`, `_set`), commandes Tauri et pile de l’UI (`ResponseDiffDialog`) qui les charge et les modifie pour la requête.
- `response_diff(collection_id, a, b, ignores, by_id, on_change)` : `ResponseRef` = `Live { execId }` | `History { id }` | `Text { body }` ; chaque `Change` part sur le `Channel`, la commande rend `DiffSummary { format, changes }`.
- Matrice : `matrix_send(collection_id, request_id, env_ids, on_event) -> Vec<ExecId>` ; `uf_core::matrix::prepare_all` prépare la requête pour chaque environnement (`SendContext.environment`), puis tous les envois sont remis au même `HttpEngine` sans attente (multi curl). `MatrixEvent { envId, index, event }` arrive par le canal.
- UI : boutons « Comparer… » et « Matrice d’environnements » dans l’en-tête de la requête. `ResponseDiffDialog` : sources réponse courante / historique, appariement par `id`, ignores (ajout, retrait), liste des changements et patchs. `MatrixDialog` : environnements à cocher, confirmation si protégés (`general.confirmations.sendProtected`), colonnes statut / durée / taille, différences contre la première colonne et bouton « Voir le diff ».
- Traductions : `locales/{fr,en,es}/compare.ftl` et nouvelles erreurs dans `errors.ftl`.
- Tests : 14 unités dans `response::diff`, `crates/uf-core/tests/response_diff.rs` (5 tests, dont la matrice de 3 environnements sur `/delay/500` : durée totale ≈ 500 ms et journaux `receivedAt` dans une fenêtre < 250 ms), CRUD `uf-db`, 2 tests UI `packages/ui/src/request/compare.test.tsx`.

## Écarts et limites
- Gros bodies : les deux bodies sont encore lus en mémoire (serde_json, quick-xml) ; le canal diffuse les `Change` au fil de la comparaison mais il n’y a pas de tokenizer JSON en flux ni d’affichage des positions dans le visualiseur virtuel.
- Deux branches git / snapshots : non branchés dans l’UI ; `ResponseRef::Text` permet de comparer un contenu chargé par ailleurs, mais il n’y a pas de commande dédiée « snapshot ou branche ».
- XML : le contenu mixte (texte et éléments mêlés) est comparé par texte agrégé ; l’ordre des enfants reste significatif et l’index XPath compte les frères de même nom à partir de 1.
- Avec `by_id`, le chemin d’un élément modifié suit sa position dans la seconde réponse ; les expressions ignorées restent des JSONPath évalués sur les positions des deux arbres.
- Linux et l’app lancée restent à vérifier.
