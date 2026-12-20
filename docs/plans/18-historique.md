# 18 : Historique et rejeu

**Phase** P1 · **Statut** à faire · **Dépend de** 13, 17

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
- [ ] 100 000 entrées : recherche < 100 ms, liste fluide.
- [ ] Le rejeu à l'identique émet exactement la même requête (vérifié par le journal du backend de test).
- [ ] Aucune valeur secrète en clair dans la base avec les réglages par défaut.
