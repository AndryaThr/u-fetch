# 21 : Git de base (aperçu, graphe, opérations courantes)

> Un aperçu git pour chaque collection et un petit gestionnaire git intégré : changements, commit, branches, fetch/pull/push, stash, historique avec git graph. Le gestionnaire complet est le plan [37](37-git-gestionnaire-avance.md).

**Phase :** P1 · **Dépend de :** [02](02-spikes-techniques.md) (spike git), [11](11-gestionnaire-collections.md), [12](12-arbre-collection.md)

## 1. Aperçu git de chaque collection
- **Dans le gestionnaire de collections** : branche courante ; avance/retard sur l'upstream (selon le dernier fetch, sans appel réseau) ; nombre de modifications non commitées ; dernier commit (message, auteur, date relative) ; **mini graphe** des 20 derniers commits.
- **Barre d'état** de la collection ouverte : branche (clic pour changer), ↑ avance / ↓ retard, bouton de synchronisation (pull puis push), indicateur d'opération en cours (merge, rebase, conflit).
- **Badges dans l'arbre** : modifié, nouveau, supprimé, en conflit.

## 2. Panneau Git (onglets P1)
| Onglet | Fonctions P1 |
|---|---|
| **Changements** | Liste par élément (requête, environnement…) et par fichier ; stage par fichier ; annuler des modifications ; commit, amend, message ; « commit et push » |
| **Historique** | Liste des commits avec **graphe des branches et des merges** (une couleur par branche, prise du schéma de couleurs) ; badges des refs (HEAD, branches locales et distantes, tags) ; hash court, auteur, date, message ; filtres (branches, auteur, message, chemin, période, premier parent) ; détail d'un commit avec **diff texte** |
| **Branches** | Créer, basculer, supprimer, merge (fast-forward ou non), avance/retard par branche |
| Remotes (réseau) | **fetch**, **pull** (merge ou rebase), **push** (avec suivi de l'upstream) |
| **Stash** | Créer, lister, appliquer, pop, supprimer |
| Autres | `git init`, clone avec progression, identité git, console « Git » (commandes exécutées), annulation d'une opération longue |

La signature des commits est déléguée au `git` système (configuration GPG/SSH respectée).

## 3. Implémentation
- Lectures (`status`, diff, log, graphe, contenu des blobs) : **gix**, en process. Le **placement des branches (lanes)** est calculé dans le cœur (fichier `commit-graph` s'il existe), par pages ; l'UI ne dessine que les lignes visibles. Le même code servira dans la version web (plan 68).
- Réseau et opérations complexes : **CLI `git`** avec `GIT_TERMINAL_PROMPT=0` ; credential helpers ; invite d'authentification dans l'UI transmise via `GIT_ASKPASS` (petit binaire fourni). Sans `git` : clone et fetch via gix, invitation à installer git pour pousser.
- Le watcher se met en pause pendant une opération ; une seule réconciliation après.
- Collection en sous-dossier d'un dépôt : `git` lancé à la racine, filtré sur le chemin.

## 4. Sécurité des opérations
- Confirmation qui **montre ce qui sera perdu** pour toute opération destructrice (annulation de modifications, suppression d'une branche non fusionnée).
- **Aucune opération réseau sans action de l'utilisateur** (fetch automatique désactivé par défaut).

## Critères d'acceptation
- [ ] Cycle complet sans quitter l'app : cloner → modifier → commiter → pousser.
- [ ] Historique avec graphe sur un dépôt de 100 000 commits : premier écran < 300 ms, défilement à 60 fps (banc).
- [ ] L'aperçu git du gestionnaire ne déclenche aucun appel réseau (test hors ligne).
