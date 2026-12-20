# 21 : Git de base (aperçu, graphe, opérations courantes)

**Phase** P1 · **Statut** partiel (lectures status/overview/log/branches et panneau en lecture) · **Dépend de** 02 (spike git), 11, 12 · **Suite** 37

## But
Aperçu git par collection (sans réseau), badges dans l'arbre, panneau Git : changements, commit, historique avec graphe, branches, fetch/pull/push, stash. Lectures en process (gix), réseau par le CLI `git`.

## Réutiliser
- `bench/src/spikes/git.rs` (gix 0.91 : log, status, diff d'arbres ; filtrer `is_tree` dans les diffs), banc `git/log_first_screen`, `git/walk_100k`, `bench/src/data.rs::git_repo(n)`.
- `crates/uf-git` (créée au plan 11 : `init`, `clone`, `toplevel`, `has_unpushed`).

## À construire

### Lectures (`crates/uf-git`, gix ; logique sémantique portable à isoler pour le plan 68)
- `status(repo, subdir?) -> Vec<FileStatus { path, index, worktree, conflict }>` (filtré sur le sous-dossier si la collection est dans un dépôt parent).
- `overview(repo) -> Overview { branch, upstream, ahead, behind /*depuis les refs locales, sans réseau*/, dirty_count, last_commit, mini_graph /*20 derniers*/ , operation: Option<Merge|Rebase|CherryPick> }`.
- `log(repo, filter, cursor, limit) -> Page<CommitRow { id, short, parents, author, date, message, refs }>` ; filtres : branches, auteur, message, chemin, période, premier parent. Utiliser le fichier `commit-graph` s'il existe.
- `graph_lanes(page) -> Vec<LaneRow>` : placement des branches calculé dans le cœur par pages (algorithme de lanes type `git log --graph` : colonne par branche active, couleurs par indice), l'UI dessine seulement les lignes visibles.
- `commit_diff(repo, id) -> Vec<FileDiff>` (diff texte, `similar` ou `gix::diff`), `blob(repo, id, path)`.
- `branches(repo) -> Vec<Branch { name, remote, upstream, ahead, behind, merged }>`, `stash_list`.

### Écritures et réseau (CLI `git`)
- Commandes : `add`, `restore`, `commit [--amend]`, `switch`, `branch -c/-d`, `merge [--ff|--no-ff]`, `fetch`, `pull [--rebase]`, `push [-u]`, `stash push/apply/pop/drop`.
- Environnement : `GIT_TERMINAL_PROMPT=0`, `LC_ALL=C`, `GIT_ASKPASS` = petit binaire `uf-askpass` (dans `apps/desktop`, `[[bin]]`) qui relaie l'invite à l'UI par un socket local / pipe nommé et renvoie la réponse.
- Progression (`--progress`, stderr) par Channel ; annulation (tuer le process).
- Signature des commits : déléguée à `git` (config GPG/SSH de l'utilisateur).
- Sans `git` installé : clone et fetch via gix ; push → erreur `git-missing` avec invitation à installer git.
- Watcher (plan 12) en pause pendant une opération ; une seule réconciliation après.
- Console « Git » : journal des commandes exécutées et de leur sortie.

### Sécurité
- Confirmation qui montre ce qui sera perdu : `restore` (liste des fichiers et lignes), suppression de branche non fusionnée (commits concernés).
- Aucun appel réseau sans action de l'utilisateur ; `git.autoFetch` false par défaut.

### IPC et UI
- Commandes : `git_overview(collection_id)`, `git_status`, `git_log(filter, cursor)`, `git_commit_diff`, `git_stage(paths)`, `git_unstage`, `git_discard(paths)`, `git_commit(message, amend, push)`, `git_branches`, `git_switch`, `git_branch_create/delete`, `git_merge`, `git_fetch`, `git_pull`, `git_push`, `git_stash_*`, `git_identity_get/set`. Opérations longues : Channel + annulation.
- Gestionnaire (plan 11) : aperçu complet. Barre d'état : branche (clic = changer), ↑/↓, bouton Synchroniser (pull puis push), opération en cours.
- Arbre (plan 12) : badges modifié / nouveau / supprimé / conflit.
- `packages/ui/src/git/` : onglets Changements, Historique (graphe dessiné en canvas ou SVG pour les lignes visibles ; couleurs du schéma, plan 10), Branches, Stash, console.

## Banc
`git/log_first_screen` existe (budget 300 ms). Ajouter `git/graph_first_screen` (log + lanes des 50 premiers commits) avec le même budget. Défilement 60 fps : mesure E2E.

## Tests
- Intégration avec un dépôt nu local : clone → modification → commit → push → le dépôt nu contient le commit.
- Lanes : cas branche, merge, octopus, historique linéaire (tables attendues).
- Aperçu hors ligne : aucun process `git fetch` lancé, aucun accès réseau (remote factice injoignable : l'aperçu répond quand même).

## Critères d'acceptation
- [ ] Cycle complet sans quitter l'app : cloner → modifier → commiter → pousser.
- [ ] Historique avec graphe sur un dépôt de 100 000 commits : premier écran < 300 ms, défilement à 60 fps (banc).
- [ ] L'aperçu git du gestionnaire ne déclenche aucun appel réseau (test hors ligne).
## Écarts (implémentation partielle)
- Cœur `uf-git` ajoute `status`, `overview`, `log` et `branches` en s'appuyant sur la CLI git déjà présente (pas gix). Le parseur de statut lit `--porcelain=v1 -z`, `log` utilise des séparateurs littéraux (les `%x1f` ne sont pas interprétés partout), `branches` lit `ahead`/`behind` et `operation` regarde MERGE_HEAD/CHERRY_PICK_HEAD/REBASE_HEAD/rebase-*.
- `overview` reste strictement local : branche, upstream, compteurs depuis les refs locales, dernier commit, nombre de fichiers modifiés. Aucune commande réseau.
- IPC : `git_overview`, `git_status`, `git_log`, `git_branches`. UI : dialogue Git en lecture seule (aperçu, changements, historique, branches) depuis la vue collection.
- Non fait : `commit_diff`, `blob`, `graph_lanes`, diff, staging/discard/commit/switch/branch creation/merge/fetch/pull/push/stash, progression/annulation, askpass, badges dans l'arbre, console Git, bancs. Le cycle complet et l'historique graphique 100 000 commits ne sont pas validés.
- Tests : dépôt temporaire (init + commit) vérifie statut, log, branches et aperçu ; autres tests existants conservés.
