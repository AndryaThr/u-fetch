# 21 : Git de base (aperçu, graphe, opérations courantes)

**Phase** P1 · **Statut** fait pour ses critères (askpass, console, badges et barre d'état à faire, voir Écarts) · **Dépend de** 02 (spike git), 11, 12 · **Suite** 37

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
`git/log_first_screen` existe (budget 500 ms). Ajouter `git/graph_first_screen` (log + lanes des 50 premiers commits) avec le même budget. Défilement 60 fps : mesure E2E.

## Tests
- Intégration avec un dépôt nu local : clone → modification → commit → push → le dépôt nu contient le commit.
- Lanes : cas branche, merge, octopus, historique linéaire (tables attendues).
- Aperçu hors ligne : aucun process `git fetch` lancé, aucun accès réseau (remote factice injoignable : l'aperçu répond quand même).

## Critères d'acceptation
- [x] Cycle complet sans quitter l'app : cloner → modifier → commiter → pousser. Test `clone_modify_commit_push_cycle` (dépôt nu local) et actions du dialogue Git.
- [x] Historique avec graphe sur un dépôt de 100 000 commits : premier écran en 325 ms sous Windows et 336 ms sous Linux, défilement à 60 images/s (`cargo xtask bench`, plan 65).
- [x] L'aperçu git du gestionnaire ne déclenche aucun appel réseau (test hors ligne). Test `overview_works_offline_with_an_unreachable_remote` : distant injoignable, ahead/behind lus depuis les refs locales, pas de `FETCH_HEAD`, ref distante inchangée.
## Écarts (implémentation partielle)
- Cœur `uf-git` : `status`, `overview`, `log`, `branches` via la CLI git (pas gix), séparateurs littéraux pour log/branches, `operation` lit MERGE_HEAD/CHERRY_PICK_HEAD/REBASE_HEAD/rebase-*.
- Opérations ajoutées : `stage`, `unstage`, `discard`, `commit` (avec `--amend`), `switch`, `branch_create`, `branch_delete(force)`, `merge(no_ff)`, `fetch`, `pull(rebase)`, `push(set_upstream)`, `stash_push/pop/drop`. Cycles testés sur dépôts temporaires, y compris clone → modification → commit → push vers un dépôt nu local.
- IPC : `git_overview`, `git_status`, `git_log`, `git_branches`, `git_stage`, `git_unstage`, `git_discard`, `git_commit`, `git_switch`, `git_branch_create`, `git_branch_delete`, `git_merge`, `git_fetch`, `git_pull`, `git_push`, `git_stash_push`, `git_stash_pop`, `git_stash_drop`.
- UI : dialogue Git avec aperçu, changements, historique, branches ; boutons Indexer tout, Committer (message, amend), Fetch, Pull, Push, Stash et Pop stash. Pas de sélection ligne à ligne, pas de confirmation de perte, pas de clavier.
- Graphe : `uf_git::graph` (logique pure, sans E/S) place les commits en colonnes (`Lanes::push` → `LaneRow { column, color, edges, width }`), tests branche/merge/octopus/linéaire/pages. `log_page` (ordre topologique, `--skip`), `graph_page(skip, limit)` recalcule depuis le début pour raccorder les pages sans état ; IPC `git_graph`. UI : graphe SVG par ligne (couleurs de la coloration syntaxique du schéma), décorations, « Charger la suite ».
- `commit_diff` (IPC `git_commit_diff`) : diff avec le premier parent (arbre vide pour la racine), renommages, binaires, compteurs +/− ; affiché sous l'historique au clic sur un commit.
- Non fait : `blob`, badge dans l'arbre, console Git, barre d'état, askpass, progression/annulation, identité, gestion fine des opérations concurrentes, `git.autoFetch`. Le critère 100 000 commits et le test hors ligne avec remote injoignable restent à faire.
- `overview` n'appelle que des commandes locales (rev-parse, rev-list, status, log) ; aucun fetch n'est déclenché par l'aperçu.
