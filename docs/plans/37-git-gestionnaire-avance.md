# 37 : Gestionnaire git avancé

> Compléter le gestionnaire git du plan [21](21-git-base.md) pour ne plus avoir besoin d'un client externe : stage par ligne, cherry-pick, revert, reset, rebase, tags, remotes, conflits, annulation par reflog, ouverture sur la forge.

**Phase :** P2 · **Dépend de :** [21](21-git-base.md), [36](36-diff-merge-semantiques.md)

## Périmètre
| Onglet | Ajouts |
|---|---|
| **Changements** | Stage **par bloc et par ligne** ; `Signed-off-by` ; aide Conventional Commits ; scan de secrets avant commit (plan 38) |
| **Historique** | **Diff sémantique** dans le détail d'un commit (« ce commit a modifié l'URL de *Get user* et ajouté 2 tests ») ; comparaison de deux commits ou branches ; actions sur un commit : checkout (HEAD détaché), créer une branche ou un tag ici, **cherry-pick**, **revert**, **reset** (soft, mixed, hard), copier le hash, **ouvrir sur la forge** (URL déduite du remote : GitHub, GitLab, Gitea, Bitbucket, Azure DevOps) |
| **Branches** | Créer depuis n'importe quel commit, renommer, supprimer (locale ou distante), définir l'upstream, **rebase**, comparer deux branches |
| **Remotes** | Ajouter, modifier, supprimer (HTTPS ou SSH) ; fetch d'un remote ou de tous, avec prune ; pull fast-forward seulement ; push des tags ; **force-with-lease uniquement**, jamais de force simple |
| **Stash** | Fichiers non suivis inclus en option, aperçu du contenu |
| **Tags** | Créer (léger ou annoté), supprimer, pousser |
| **Conflits** | Résolution sémantique (plan 36) |
| **Annuler** | « Annuler la dernière opération » (commit, merge, reset, rebase) via le **reflog**, avec aperçu de l'état restauré |
| Autres | Édition du `.gitignore` ; détection de Git LFS et des sous-modules (signalés, non gérés) |

## Sécurité
Confirmation qui **montre ce qui sera perdu** : reset hard, suppression d'une branche non fusionnée, force-with-lease, suppression d'un tag distant. Le reflog permet de revenir en arrière.

Le rebase interactif et le blame sémantique sont le plan [60](60-git-rebase-blame.md).

## Critères d'acceptation
- [ ] Chaque opération est testée sur un dépôt de test, y compris l'annulation par reflog.
- [ ] Un push forcé simple est impossible depuis l'UI.
- [ ] Stage par ligne : le commit contient exactement les lignes sélectionnées.
