# 39 : Comparaison de réponses et matrice d'environnements

**Phase** P2 · **Statut** à faire · **Dépend de** 17, 18, 36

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
- [ ] Deux réponses identiques à l'ordre des clés près ne montrent aucune différence.
- [ ] Les chemins ignorés sont respectés.
- [ ] Matrice sur 3 environnements : envois réellement parallèles (vérifié par les horodatages du backend).
