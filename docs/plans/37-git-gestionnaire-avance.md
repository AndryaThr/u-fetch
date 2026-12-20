# 37 : Gestionnaire git avancé

**Phase** P2 · **Statut** à faire · **Dépend de** 21, 36 · **Suite** 60 (rebase interactif, blame)

## But
Compléter le panneau Git du plan 21 pour se passer d'un client externe.

## À ajouter (dans `crates/uf-git` + `packages/ui/src/git/`)

| Onglet | Ajouts | Implémentation |
|---|---|---|
| Changements | stage par bloc et par ligne ; `Signed-off-by` ; aide Conventional Commits ; scan de secrets avant commit (plan 38) | patch partiel construit dans le cœur puis `git apply --cached` ; `git commit -s` |
| Historique | diff sémantique du commit (plan 36) ; comparer deux commits/branches ; checkout (HEAD détaché), branche ou tag ici, cherry-pick, revert, reset soft/mixed/hard, copier le hash, ouvrir sur la forge | URL de forge déduite du remote (GitHub, GitLab, Gitea, Bitbucket, Azure DevOps : fonctions pures testées) |
| Branches | créer depuis un commit, renommer, supprimer (locale/distante), upstream, rebase, comparer | CLI `git` |
| Remotes | ajouter, modifier, supprimer (HTTPS/SSH) ; fetch d'un ou de tous avec prune ; pull ff-only ; push des tags ; **force-with-lease uniquement** | aucune commande `--force` simple n'existe dans l'API |
| Stash | non suivis en option, aperçu | `git stash push -u`, `git stash show -p` |
| Tags | créer léger/annoté, supprimer, pousser | |
| Conflits | résolution sémantique (plan 36) | |
| Annuler | dernière opération (commit, merge, reset, rebase) via le reflog, aperçu de l'état restauré | lecture du reflog (gix), `git reset --keep <entrée>` |
| Autres | édition du `.gitignore` ; Git LFS et sous-modules détectés et signalés, non gérés | |

## Sécurité
Confirmation qui montre ce qui sera perdu : reset hard (fichiers et lignes), suppression de branche non fusionnée (commits), force-with-lease (commits distants écrasés), suppression de tag distant. Push forcé simple impossible (aucune fonction ne le permet).

## Tests
- Chaque opération sur un dépôt de test (temporaire) + dépôt nu, y compris l'annulation par reflog.
- Stage par ligne : le commit contient exactement les lignes choisies (`git show`).
- API : aucune voie vers `push --force`.

## Critères d'acceptation
- [ ] Chaque opération est testée sur un dépôt de test, y compris l'annulation par reflog.
- [ ] Un push forcé simple est impossible depuis l'UI.
- [ ] Stage par ligne : le commit contient exactement les lignes sélectionnées.
