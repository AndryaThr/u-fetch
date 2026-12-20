# 05 : Banc de performance

> La performance est la priorité n° 1 : elle se mesure dès le premier jour, **en local**, et une régression doit être visible avant de commiter. Ce plan pose le harnais ; chaque fonction y ajoute la mesure de son budget. Le branchement en CI arrive avec le plan [69](69-ci-github.md).

**Phase :** P0 · **Dépend de :** [01](01-socle-monorepo.md), [04](04-backend-de-test.md) · **Référence :** [budgets de performance](75-reference-qualite-performance-securite.md#1-budgets-de-performance)

## Périmètre

### Harnais
- **Bancs `criterion`** sur les crates du cœur (`uf-store`, `uf-vars`, `uf-exec`, puis `uf-script`, `uf-runner`…), dans `bench/` et `crates/*/benches/`.
- **Harnais E2E** : lance l'app ou le CLI, mesure du lancement du process jusqu'à l'événement `ui-ready` émis par l'UI, somme des RSS de l'arbre de process, fps de défilement (Performance API).
- **Générateurs de jeux de données** déterministes : collection de 1 000 et 10 000 requêtes, dépôt git de 100 000 commits, JSON de 500 Mo (servi par `/json/large` du backend de test).
- **Comparatif `curl`** : 10 000 requêtes vers le backend de test, surcoût d'envoi au p50.

### Exécution locale
- `cargo xtask bench` : lance tous les bancs, compare au **dernier résultat de référence** enregistré pour la branche principale (`bench/baseline/<os>.json`, régénéré par `cargo xtask bench --save-baseline`), et affiche un tableau des écarts.
- **Régression de plus de 10 % ou dépassement de budget : la commande échoue** (code 1). Le hook git `pre-push` facultatif installé par `cargo xtask hooks` la lance.
- `cargo xtask bench --only <nom>` pour itérer sur une mesure.
- Historique des mesures conservé localement (`bench/history/`, ignoré par git), avec un rapport HTML.
- Machine de référence pour les valeurs absolues : 4 cœurs, 16 Go de RAM, SSD. Sur une autre machine, seuls les écarts relatifs comptent.

### Règle de conception (s'applique à tous les plans)
Toute opération qui peut dépasser 16 ms passe hors du thread UI. Toute opération qui peut dépasser 100 ms affiche une progression et peut être annulée.

### Budgets ajoutés par les plans
Chaque plan de fonction qui a un budget dans la [table de référence](75-reference-qualite-performance-securite.md#1-budgets-de-performance) ajoute sa mesure au banc **dans la même PR**. Exemples : ouverture de 10 000 requêtes (plan 12), surcoût d'envoi (plan 13), JSON de 500 Mo (plan 17), graphe git (plan 21), script pre-request (plan 26), runner (plan 30), délai d'automatisation (plan 31), journal temps réel (plan 41), mock (plan 55), moteur de charge (plan 62).

## Critères d'acceptation
- [x] `cargo xtask bench` tourne sous Windows et sous Linux et compare à la référence. *(Windows vérifié ; Linux à vérifier.)*
- [x] Une régression artificielle de 15 % fait échouer la commande.
- [x] Les mesures des spikes (plan 02) sont les premières entrées de la référence.
