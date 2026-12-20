# 38 : Comparaison de réponses et matrice d'environnements

> Diff sémantique JSON/XML entre deux réponses, et envoi de la même requête sur plusieurs environnements en parallèle.

**Phase :** P2 · **Dépend de :** [16](16-visualiseur-reponse.md), [17](17-historique.md), [35](35-diff-merge-semantiques.md)

## Diff de réponses
- Entre deux envois successifs, deux entrées d'historique, deux environnements, ou deux branches git.
- Diff **sémantique** sur l'arbre JSON (et XML : indépendant de l'ordre des attributs, du formatage et des préfixes de namespace), avec le moteur du plan 35.
- **Chemins ignorés** (`$.timestamp`, `$..id`) mémorisés par requête.
- Gros bodies : diff calculé dans le cœur, en flux, affiché dans le visualiseur virtuel.

## Matrice d'environnements
- La même requête est envoyée **en parallèle** sur plusieurs environnements (dev, staging, prod).
- Réponses côte à côte, statut, durée, différences mises en évidence.
- Les environnements protégés demandent confirmation.

## Critères d'acceptation
- [ ] Deux réponses identiques à l'ordre des clés près ne montrent aucune différence.
- [ ] Les chemins ignorés sont respectés.
- [ ] Matrice sur 3 environnements : envois réellement parallèles (vérifié par les horodatages du backend).
