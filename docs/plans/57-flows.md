# 57 : Flows (éditeur visuel des automatisations)

> Le même fichier `.auto.yaml` vu comme un graphe, avec branches conditionnelles et étapes parallèles. Toujours diffable, toujours exécutable par `ufetch run`.

**Phase :** P4 · **Dépend de :** [30](30-automatisations-etapes.md), [31](31-automatisations-boucles.md), [32](32-automatisations-pagination-sorties.md)

## Périmètre
- **Éditeur en graphe** : nœuds = étapes, groupes, boucles ; arêtes = ordre et passage des sorties. Bascule liste ↔ graphe sans perte.
- **Branches conditionnelles** : nœud « si / sinon » sur une expression.
- **Étapes parallèles** : branches exécutées simultanément, puis jonction.
- **`concurrency`** sur les boucles (itérations en parallèle, plafonnées).
- Le format reste textuel ; la disposition du graphe est calculée automatiquement (pas de coordonnées dans le fichier, donc pas de diff parasite).
- Exécution en direct affichée sur le graphe (état de chaque nœud).

## Critères d'acceptation
- [ ] Une automatisation éditée en graphe puis en liste produit le même fichier.
- [ ] Deux branches parallèles s'exécutent réellement en parallèle (horodatages du backend).
- [ ] `concurrency: 4` ne dépasse jamais 4 requêtes simultanées.
