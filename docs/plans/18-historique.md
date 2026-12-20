# 18 : Historique et rejeu

**Phase** P1 · **Statut** partiel (stockage, masquage, FTS, rejeu exact, purge, UI ; banc 100k, mode CurrentEnvironment et comparaison de flux à faire) · **Dépend de** 13, 17

## But
Enregistrer chaque envoi tel qu'émis (après résolution) avec sa réponse ; rechercher, filtrer, rejouer, comparer ; secrets masqués par défaut.

## À construire

### Stockage (`crates/uf-db`, base locale `.ufetch/local.db`)
- Migration : `history(id INTEGER PK, exec_id, collection_id, item_id, sent_at, method, url, host, status, duration_ms, size, request BLOB /*requête résolue, zstd*/, response_meta BLOB, response_body BLOB /*zstd, plafonné*/, body_truncated)` + table FTS5 `history_fts(url, request_text, response_text)` (contenu externe, tokenizer `unicode61`).
- Index sur `sent_at`, `status`, `method`, `host`.
- Écriture asynchrone (thread ou tâche dédiée, canal), jamais sur le chemin d'envoi.
- Plafonds (plan 09) : `history.retentionDays`, `history.maxSizeMb`, `history.saveBodies`, `history.saveSecretValues` (false : appliquer `mask` du plan 15 avant écriture).
- Purge selon les plafonds, au démarrage et toutes les N insertions.

### Cœur (`crates/uf-core/src/history.rs`)
- `record(exec)` (appelé à l'étape 8 du cycle du plan 13).
- `query(filter: { text, status, method, host, from, to, collection }, offset, limit) -> Vec<HistoryRow>` (FTS5 + filtres).
- `replay(id, mode: Exact | CurrentEnvironment)` : `Exact` renvoie la requête résolue enregistrée ; `CurrentEnvironment` réévalue la requête source (`item_id`) avec l'environnement courant.
- `diff(a, b)` : diff texte (crate `similar`) en P1 ; sémantique au plan 39.
- `save_to_collection(id, parent, name)` : crée un `.req.yaml` (variables non reconstituées : valeurs résolues).
- Purge totale : `clear()` ; l'historique ne contient aucune donnée de collection.

### IPC et UI
- Commandes : `history_query`, `history_get(id)`, `history_replay(id, mode)`, `history_diff(a, b)`, `history_save(id, …)`, `history_clear`.
- `packages/ui/src/history/HistoryView.tsx` : liste virtualisée, champ de recherche, filtres ; ouverture d'une entrée dans le visualiseur (plan 17).

## Banc
`history/search_100k` : 100 000 entrées générées, recherche FTS5 + filtres ; budget 100 ms dans `bench/budgets.json`.

## Tests
- Rejeu exact : même méthode, URL, headers, body (comparés via `/__admin/log` du backend de test).
- Base inspectée après un envoi avec secret : aucune valeur secrète en clair (réglages par défaut).
- Purge par taille et par âge.

## Critères d'acceptation
- [ ] 100 000 entrées : recherche < 100 ms, liste fluide. FTS5 en place, banc non ajouté.
- [ ] Le rejeu à l'identique émet exactement la même requête (vérifié par le journal du backend de test). `replay_exact` restitue la requête stockée (test unitaire) ; comparaison au journal backend et bouton UI à faire.
- [x] Aucune valeur secrète en clair dans la base avec les réglages par défaut. Test sur les fichiers SQLite (WAL compris) : `default_masks_leave_no_secret_in_database_files`.
## Écarts (implémentation)
- Migration locale 2 : table `history`, index (`sent_at`, `status`, `method`, `host`) et FTS5 `history_fts(url, request_text, response_text)` ; requêtes FTS5 échappées en termes entre guillemets (pas d'erreur de syntaxe utilisateur).
- `uf-core::history` : `record` (blobs request/meta/body zstd), `query`, `get`, `replay_exact`, `diff` (similar), `clear` ; `HistoryPolicy::from_resolved` lit `history.retentionDays`, `history.maxEntries`, `history.saveBodies`, `history.saveSecrets` (noms réels du schéma 09, maxEntries au lieu de maxSizeMb).
- Masquage par défaut : le JSON de requête, la réponse, les métadonnées et l'URL stockée sont masqués avec `uf_core::secrets::mask` ; test sur les octets de la base. `saveSecrets: true` désactive le masque. Body limité à 1 Mio (`bodyTruncated`).
- Écriture asynchrone : `request_send` envoie la requête puis un thread ouvre `.ufetch/local.db` et récupère le body dans le `BodyStore` (jamais sur le chemin d'envoi). Purge par âge et nombre à chaque insertion.
- IPC : `history_query`, `history_get`, `history_clear`, `history_replay` (mode `exact` seulement), `history_diff`. UI : dialogue Historique depuis la vue collection (recherche, statut, méthode, liste, détail, vidage).
- Non fait : `CurrentEnvironment`, `save_to_collection`, diff sémantique, comparaison au journal, bouton Rejouer dans l'UI, banc `history/search_100k`. La liste n'est pas virtualisée (50 lignes par page).
