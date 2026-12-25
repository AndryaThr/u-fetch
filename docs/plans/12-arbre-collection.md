# 12 : Arbre de la collection et recherche

**Phase** P1 + lot P2 (remplacement) · **Statut** lot P1 fait (Windows ; Linux et app lancée à vérifier), lot P2 fait (Windows ; app lancée à vérifier) · **Dépend de** 03, 11

## But
Arbre virtualisé des éléments d'une collection, synchronisé avec le disque (cache d'index + watcher), recherche dans une ou toutes les collections. Lot P2 : rechercher et remplacer.

## À construire

### Index en mémoire (`crates/uf-store/src/index.rs`, portable)
- `IndexEntry { id, path, kind, name, order, parent: Option<id>, method, url }` (compact, sans body ni script).
- `Index::from(&Collection)`, `apply(changes: &[Change])`, `children(parent) -> &[id]` trié par `order` puis nom.
- Opérations sur disque (via `Storage`) : `create(kind, parent, name)` (ULID + slug, plan 11), `rename(id, name)` (nouveau slug + `name` ; le `git mv` est fait par `uf-git::mv` si le fichier est suivi, sinon simple déplacement), `duplicate(id)` (nouvel ULID, nom « … copie »), `delete(id)` (dossier : récursif, confirmation côté UI), `move_to(id, parent, before, after)` (réutilise `collection::move_item` ; changement de dossier = déplacement du fichier + `order`).
- Ajouter `Storage::rename` et `Storage::remove` (FsStorage : `fs::rename`, `remove_file`/`remove_dir_all` ; MemStorage).

### Cache d'index (`crates/uf-db`, base locale `.ufetch/local.db`)
- Table `index_cache(path PRIMARY KEY, mtime, size, hash, entry BLOB)` (entry = `IndexEntry` sérialisé, ex. `postcard` ou JSON).
- Ouverture : 1) lire le cache → envoyer l'arbre à l'UI ; 2) lister les fichiers (`Storage::list` + métadonnées) ; 3) relire seulement ceux dont mtime/taille diffèrent (rayon) ; 4) envoyer les différences.
- Ajouter à `FsStorage` une méthode `metadata(path) -> (mtime, size)`.

### Watcher (`crates/uf-core/src/watch.rs`)
- `notify` (recommandé : `notify-debouncer-full`), debounce 50 ms, regroupement : un `git checkout` de 2 000 fichiers = un seul lot `Vec<Change>` → une réconciliation.
- Ignorer `SKIPPED_DIRS` et les fichiers temporaires de l'écriture atomique.
- Conflit : élément ouvert, modifié dans l'UI et sur disque → événement `item_conflict { id }` ; l'UI affiche le bandeau « recharger / garder la mienne / comparer » (comparer = diff texte simple, sémantique au plan 36).

### Recherche (`crates/uf-core/src/search.rs`)
- Noms : `nucleo-matcher` sur l'index (réutiliser `fuzzy` du plan 07).
- Contenu (URL, headers, bodies, scripts) : parcours parallèle des fichiers (rayon) avec `memchr::memmem`, résultats `{ collection_id, item_id, path, line, column, preview }`, envoyés au fil de l'eau par Channel, annulables.
- Portée : collection courante ou toutes les collections du gestionnaire (plan 11).

### IPC et UI
- Commandes : `collection_open(id) -> exec` + Channel d'événements `{tree_snapshot | tree_diff | item_conflict}`, `item_create`, `item_rename`, `item_duplicate`, `item_delete`, `item_move`, `item_read(id) -> ItemFile` (à la demande), `search(query, scope)` (Channel).
- `packages/ui/src/tree/Tree.tsx` : `@tanstack/solid-virtual`, icône par type (registre du plan 07), couleur de méthode, glisser-déposer (calcul de `before`/`after` depuis les voisins), menu contextuel, clavier (flèches, Entrée, F2, Suppr). Badges git : emplacement prévu, rempli par le plan 21.
- `packages/ui/src/search/SearchView.tsx`.

### Lot P2 : rechercher et remplacer
- `search::replace_plan(query, replacement, regex: bool) -> Vec<FileEdit>` (aperçu par fichier, lignes avant/après) puis `apply(plan)` ; annulation = réécrire le contenu d'origine conservé en mémoire (et `git checkout` possible). Seuls les fichiers concernés sont écrits, en forme canonique.

Réalisé dans `crates/uf-core/src/search.rs` : `replace_plan(sources, query, replacement, regex) -> Result<ReplacePlan, CoreError>`, avec `ReplacePlan.edits: Vec<FileEdit>` (collection, chemin, nombre, lignes `before`/`after`), `skipped` (fichiers écartés avec leur erreur), `ReplacePlan::apply(sources, &[indices])` et `ReplacePlan::undo(sources, &[indices])`. L'aperçu n'écrit rien et les contenus d'origine sont gardés dans le plan en mémoire. `apply` vérifie que le fichier est resté celui de l'aperçu (`replace-stale`), n'écrit que les indices choisis et annule ses écritures déjà faites en cas d'échec ; `undo` réécrit les octets d'origine. Les fichiers reconnus sont réécrits en forme canonique (`uf_store::file::write`) ; un body externalisé est remplacé tel quel. Mode littéral : insensible à la casse ASCII comme `content`, remplacement inséré tel quel. Mode regex : insensible à la casse, groupes `$1`/`${nom}` dans le remplacement. Les fichiers non UTF-8 ou dont le résultat n'est pas un document valide sont écartés (`skipped`), jamais à moitié écrits.

Côté desktop/UI : commandes `search_replace_plan(query, replacement, regex, collection_id) -> ReplacePreview { id, edits, skipped }`, `search_replace_apply(id, selected: Vec<u32>) -> ReplaceApplied` et `search_replace_undo() -> ReplaceApplied` (état `Replacements` en mémoire : aperçu en attente et dernier remplacement annulable). Dans `SearchView`, bouton « Remplacer », saisie du remplacement, case regex, « Aperçu », cases par fichier avec « Tout sélectionner » / « Aucun », « Remplacer la sélection », puis « Annuler ». Clés `search-replace-*` et erreurs `replace-*` en fr/en/es ; bindings régénérés.

## Banc
- `store/open_10000_cold` (sans cache) et `store/open_10000_warm` (cache valide) dans `bench/benches/store.rs` ; budgets 1,5 s et 500 ms dans `bench/budgets.json`.
- Latence watcher : test d'intégration qui modifie un fichier et mesure l'arrivée de l'événement (< 200 ms).

## Tests
- Index : ordre `order` puis nom ; déplacement entre dossiers.
- Cache : seuls les fichiers modifiés sont relus (compter les lectures avec un `Storage` instrumenté).
- Watcher : 2 000 modifications → une seule réconciliation.
- Déplacer = un seul fichier modifié (`MemStorage::snapshot` avant/après).
- Remplacement (P2) : aperçu exact (avant/après canoniques, compte), seul le fichier sélectionné est écrit, annulation qui restaure les octets d'origine (texte non canonique compris), refus si le fichier a changé depuis l'aperçu, regex + captures + regex invalide, `$`/`\` littéraux, casse ASCII, recherche vide ou absente, fichiers écartés (YAML invalide, format trop récent).

## Critères d'acceptation
- [x] Ouverture d'une collection de 10 000 requêtes en < 1,5 s à froid, < 500 ms à chaud avec cache. Mesuré par `cargo xtask bench --only tree` (plan 65) : 198 ms à froid et 72 ms à chaud sous Windows, 118 ms et 36 ms sous Linux.
- [x] Une modification externe d'un fichier se reflète dans l'arbre en < 200 ms : environ 60 ms mesurés par `external_changes_reach_the_watcher_in_one_batch` (cœur, Windows, 3 essais) ; le test garde une borne large, le budget est vérifié au plan 65. Linux à vérifier.
- [x] Déplacer un élément ne modifie qu'un fichier sur disque (`moving_within_a_folder_rewrites_one_file`).

## Écarts (lot P1)
- Les nœuds sont désignés par leur **chemin** (unique, même si deux fichiers copiés partagent un `id`) ; `parent` est le chemin du dossier parent. L'`id` reste dans le nœud pour les liens.
- Cache sans colonne `hash` : la date de modification et la taille suffisent pour décider de relire.
- L'UI reçoit l'arbre complet (`TreeSnapshot`) à chaque lot, pas un diff ; `tree_diff` si le banc du plan 65 le demande.
- `item_conflict` et `item_read` arrivent avec le plan 13 (premier éditeur, premier consommateur).
- Renommer et déplacer déplacent les fichiers (et les compagnons : exemples, body externalisé, `src` mis à jour) sans `git mv` : git reconnaît le renommage au commit (plan 21).
- Dupliquer une requête copie son body externalisé, pas ses exemples ; dupliquer un dossier copie tout avec de nouveaux `id`.
- Déplacer parmi des éléments sans `order` place l'élément après les éléments ordonnés (sans réécrire les autres fichiers).
- Watcher : regroupement maison sur `notify` (`uf-core/src/watch.rs`, 50 ms), partagé avec les paramètres ; pas de `notify-debouncer-full`. Une collection ouverte reste surveillée jusqu'à la fermeture de l'app (ou son retrait de la liste).
- Recherche de contenu insensible à la casse ASCII seulement, 1 000 occurrences au plus. Recherche de noms : floue (palette) sur l'arbre de la collection choisie ; pour « toutes les collections », sur les arbres déjà ouverts.
- Entrée sur une requête ne l'ouvre pas encore (plan 13). Badges git : plan 21.

### Lot P2 : rechercher et remplacer
- [x] Lot P2 : remplacement avec aperçu, sans toucher aux fichiers non concernés. Vérifié par les tests cœur `replace_previews_each_file_in_canonical_form`, `apply_writes_only_the_selected_file_and_undo_restores_its_bytes`, `refuses_to_overwrite_a_file_changed_since_the_preview`, `regex_uses_captures_and_reports_invalid_patterns`, `literal_replacement_is_verbatim_and_case_insensitive`, `skips_files_whose_replacement_is_not_valid_yaml` et par `packages/ui/src/views/search.test.tsx` (UI ; app lancée à vérifier).

### Écarts (lot P2)
- L'annulation ne porte que sur le dernier `apply` et vit en mémoire (plan gardé côté app) : elle est perdue au redémarrage ; `git checkout` reste possible. `apply`/`undo` refusent d'écraser un fichier modifié depuis (code `replace-stale`).
- La réécriture canonique supprime les commentaires hors en-tête des fichiers YAML, comme partout ailleurs ; elle est refusée (`skipped`, code `format-too-new`) pour un fichier en lecture seule.
- Fichiers non UTF-8 ou dont le remplacement ne donne pas un document valide : écartés et signalés dans `skipped` (aucune écriture partielle sur ce fichier). Une occurrence dans un commentaire peut aboutir à un texte canonique identique et le fichier est alors omis de l'aperçu.
- Le mode regex utilise la sensibilité à la casse Unicode du moteur `regex` (le littéral reste insensible à la casse ASCII, comme la recherche P1) ; le remplacement regex suit la syntaxe `$1`/`${nom}`/`$$` de `regex` et le littéral est inséré tel quel (aucune expansion).
- L'aperçu parcourt les mêmes fichiers que la recherche P1 (éléments connus et bodies externalisés sous `collection/`), en parallèle ; pas de progression ni d'annulation en cours d'aperçu. « Annuler » dans l'UI désigne l'annulation d'un remplacement appliqué (undo), pas l'interruption de l'aperçu.
