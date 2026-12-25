# 37 : Gestionnaire git avancé

**Phase** P2 · **Statut** fait (Windows ; Linux et app lancée à vérifier) · **Dépend de** 21, 36 · **Suite** 60 (rebase interactif, blame)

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
| Annuler | dernière opération (commit, merge, reset, rebase) via le reflog, aperçu de l'état restauré | lecture du reflog, `git reset --keep <entrée>` |
| Autres | édition du `.gitignore` ; Git LFS et sous-modules détectés et signalés, non gérés | |

## Sécurité
Confirmation qui montre ce qui sera perdu : reset hard (fichiers et lignes), suppression de branche non fusionnée (commits), force-with-lease (commits distants écrasés), suppression de tag distant. Push forcé simple impossible (aucune fonction ne le permet).

## Tests
- Chaque opération sur un dépôt de test (temporaire) + dépôt nu, y compris l'annulation par reflog.
- Stage par ligne : le commit contient exactement les lignes choisies (`git show`).
- API : aucune voie vers `push --force`.

## Critères d'acceptation
- [x] Chaque opération est testée sur un dépôt de test, y compris l'annulation par reflog.
- [x] Un push forcé simple est impossible depuis l'UI.
- [x] Stage par ligne : le commit contient exactement les lignes sélectionnées.

## Réalisé

### Cœur (`crates/uf-git`)
- `patch.rs` (portable, sans E/S) : lecture du diff unifié en blocs et lignes numérotées (`FilePatch`, `DiffHunk`, `DiffLine`), construction du patch partiel (ajouts non choisis retirés, suppressions non choisies converties en contexte, en-têtes recalculés) et diff synthétique d'un fichier non suivi. `file_patch`, `stage_lines` l'appliquent par `git apply --cached --recount` ; la copie de travail ne bouge pas.
- `forge.rs` : analyse des URL HTTPS, SSH et scp-like ; liens de commit, de branche et de comparaison, fonctions pures testées pour GitHub, GitLab (sous-groupes inclus), Gitea/Codeberg, Bitbucket et Azure DevOps.
- `conventional.rs` : lecture et construction d'un titre Conventional Commits (type, portée, `!`, `BREAKING CHANGE:`).
- `commit_signed` (`git commit --signoff`), `staged_files` et `commit_checked` : point d'entrée du scan de secrets avant commit du plan 38 (le contrôle reçoit les fichiers indexés et renvoie `Err` pour bloquer).
- Historique : `checkout_detached`, `branch_create_at`, `tag_create` (léger/annoté), `tag_delete`, `push_tag`, `delete_remote_tag`, `tags`, `cherry_pick`, `revert`, `reset` (`ResetMode`), `reset_preview`, `reflog`, `undo_preview`, `undo`, `reflog_preview`, `reflog_restore` (`git reset --keep`). `operation`/`proceed`/`abort` reconnaissent aussi `revert`.
- Branches : `branch_rename`, `branch_delete_remote`, `set_upstream`, `rebase`, `branch_unmerged` (commits que la suppression perdrait), `remote_branches`.
- Remotes : `remotes`, `remote_add`, `remote_set_url`, `remote_remove`, `fetch_prune` (un distant ou tous), `pull_ff_only`, `push_force_with_lease` — seule variante de push forcé de l'API.
- Stash : `stash_push_with` (non suivis en option), `stash_list`, `stash_show`, `stash_apply_at`, `stash_pop_at`, `stash_drop_at`. `git_semantic::stash_pop_index` / `stash_apply_index` réutilisent la résolution sémantique.
- `read_ignore` / `write_ignore`, `extras` (LFS et sous-modules signalés).
- `crates/uf-core/src/git_semantic.rs` : `stash_pop_index` et `stash_apply_index` ; le reste est réexporté par `uf_core::git`.

### UI et IPC
- `GitDialog` devient un dialogue à onglets : Changements, Historique, Branches, Remotes, Remisage, Étiquettes, Conflits, Annuler, Outils ; un conflit ou une opération en cours ouvre l'onglet Conflits.
- Changements : liste des fichiers, diff par fichier (`gitFileDiff`), cases à cocher par ligne et bouton par bloc, « Indexer la sélection » (`gitStageLines`), « Tout indexer »/« Tout désindexer », aide Conventional Commits, case `Signed-off-by`, commit par `gitCommit` (qui passe par `commit_checked`).
- Historique : graphe et diff de commit (plan 36), comparaison libre de deux références, copie du hash, lien de forge (`gitCommitUrl` + `openExternal`), HEAD détaché, branche/tag ici, cherry-pick, revert, reset soft/mixed/hard avec aperçu avant confirmation.
- Branches : création depuis un commit ou une branche, bascule, fusion, comparaison, rebase, renommage, upstream (définir/retirer), suppression locale avec compte de commits non fusionnés, suppression distante. Remotes : CRUD, fetch/prune (un ou tous), pull ff-only, force-with-lease avec confirmation du retard distant. Remisage : message, non suivis, aperçu, appliquer/restaurer/supprimer par entrée. Étiquettes : léger/annoté sur un commit, suppression locale/distante, push. Annuler : aperçu de la dernière opération et du reflog, restauration `reset --keep`. Outils : `.gitignore` éditable, alertes LFS/sous-modules, driver de merge.
- 44 commandes Tauri ajoutées ou modifiées dans `apps/desktop/src-tauri/src/lib.rs`, types exposés dans `packages/ui/src/bindings.ts` et `apps/desktop/src/bindings.ts`, interface `Transport` et transport Tauri à jour, clés Fluent fr/en/es.
- Tests : `crates/uf-git/tests/advanced.rs` (11 tests sur dépôts temporaires et nu : stage par ligne vérifié par `git show`, commit signé, contrôle bloquant, cherry-pick/revert/reset, tags, reflog pour commit/merge/reset/rebase, remotes en dépôt nu avec force-with-lease et ff-only, rebase, stash, .gitignore/extras, absence de `push --force`) ; tests unitaires `patch`, `forge`, `conventional` ; `crates/uf-core/tests/git_semantic.rs` toujours vert ; côté UI, 21 tests dans `tools.test.tsx` dont 6 nouveaux sur les onglets ; bindings générés vérifiés par `cargo test -p uf-desktop --test bindings`.

## Décisions et écarts
- Le reflog est lu par la CLI `git reflog` (le plan citait gix) : pas de nouvelle dépendance, même sélection `HEAD@{n}`. L'annulation utilise l'entrée trouvée par l'analyse des messages (`rebase (start)` pour un rebase) puis `git reset --keep`.
- Pas de désindexation ligne par ligne : la vue « Indexé » (HEAD → index) est en lecture, on désindexe le fichier entier ou tout. Seul le stage partiel était demandé ; `unstage_lines` n'est pas exposé.
- Stage partiel refusé (`git-partial-unsupported`) pour un binaire, une suppression totale partielle ou une ligne sans fin de ligne supprimée : il faut alors indexer le fichier entier. Les fichiers non suivis reçoivent un diff synthétique et acceptent la sélection de lignes.
- Le scan de secrets lui-même reste le plan 38. L'API est prête (`staged_files`, `commit_checked`) et la commande commit passe déjà par `commit_checked` avec un contrôle neutre qui recevra le scan.
- Les URL de forge sont reconnues au nom d'hôte : `github.com`, `*gitlab*`, `bitbucket.org`, `codeberg.org` ou `*gitea*`, `dev.azure.com`/`*.visualstudio.com`. Un hôte inconnu ne produit aucun lien (pas de lien faux) ; Azure DevOps n'a pas de lien de comparaison.
- `git pull` passe désormais toujours par `--ff-only` dans l'IPC ; l'ancien `pull` avec rebase reste dans `uf-git` sans être exposé. Ajout de `git_fetch` avec `prune` et de `git_stash_*` ciblés par index (signatures internes modifiées en conséquence).
- Un push forcé est impossible hors `push_force_with_lease` ; un test parcourt le code des fonctions de push pour le vérifier. `git rm --force` existant n'a rien à voir avec le push.

## Reste
- Vérification Linux et dans l'application lancée (non faites dans ce worktree : seuls les tests automatiques ont tourné).
- Brancher le scan de secrets du plan 38 dans `commit_checked` et exposer éventuellement un réglage `git.scanBeforeCommit`.
- Le bouton « Tout sélectionner » dans un diff n'existe pas : on sélectionne bloc par bloc ou ligne à ligne.

## Révision du plan 65

- Le pull suit `git.pullMode` : avance rapide si possible, sinon fusion ou rebase. `--ff-only` partout rendait ce réglage sans effet et faisait échouer la synchronisation après commit dès que le distant avait avancé. Les conflits passent par le même écran qu'une fusion.
