# 60 : Git : rebase interactif et blame sémantique

**Phase** P4 · **Statut** fait (Windows ; Linux à vérifier) · **Dépend de** 36, 37

## But
Réorganiser des commits dans une liste (rebase interactif) ; savoir qui a modifié un champ en dernier (blame sémantique).

## À construire

### Rebase interactif (`crates/uf-git`)
- `rebase_plan(repo, base) -> Vec<TodoItem { commit, action: Pick | Squash | Fixup | Reword(msg) | Drop }>`.
- Exécution : `git rebase -i <base>` avec `GIT_SEQUENCE_EDITOR` = sous-commande interne qui écrit la todo list fournie, et `GIT_EDITOR` pour les messages (`reword`, `squash`) ; ou `git rebase --interactive` piloté par fichier todo. Conflit : résolution sémantique (plan 36), puis `--continue` / `--abort`. Annulation par reflog (plan 37).
- Aperçu du résultat avant exécution (liste finale des commits et messages).
- UI : glisser-déposer pour réordonner, menu par commit (squash, fixup, renommer, supprimer).

### Blame sémantique
- `field_blame(repo, item_id, path /*ex. "headers[Authorization]"*/) -> Vec<FieldVersion { commit, author, date, message, value }>` : parcourir l'historique des fichiers portant cet `id` (suivi des renommages par ULID, plan 36), comparer le champ entre versions successives avec le diff sémantique ; la plus récente modification en tête.
- UI : clic sur un champ (URL, header, assertion…) → « modifié par X dans <commit> » ; navigation vers les versions précédentes du champ.

## Tests
- Rebase qui réordonne et fusionne : même arbre et mêmes messages que `git rebase -i` avec la même todo list.
- Blame d'un header après renommage du fichier : bon commit.

## Critères d'acceptation
- [x] Un rebase interactif qui réordonne et fusionne des commits donne le même résultat que `git rebase -i`. — `crates/uf-git/tests/rebase.rs::rebase_interactif_donne_le_meme_arbre_et_les_memes_messages_que_git` compare `HEAD^{tree}` et les messages avec un `git rebase -i` manuel sur la même todo list (pick C, pick A, squash D, fixup B, drop E).
- [x] Le blame d'un header renvoie le bon commit même après des renommages du fichier. — `crates/uf-core/tests/git_semantic.rs::blame_d_un_header_suit_les_renommages_par_ulid` : fichier déplacé et réécrit (git n'y voit pas un renommage), ancien chemin repris par un autre élément ; `headers[Authorization].value` renvoie les commits d'Alice puis de Charlie, auteur, date, message et valeur compris.

## Réalisé

### Cœur (`crates/uf-git/src/rebase.rs`, réexporté par `uf-git`)
- `rebase_plan` liste `base..HEAD` du plus ancien au plus récent, en `pick`.
- `TodoItem { commit, action }`, `TodoAction::{Pick, Squash, Fixup, Reword(String), Drop}` (serde : `{ action: "reword", message: "…" }`).
- `rebase_preview(dir, base, &todo) -> RebasePreview { commits: Vec<RebasePreviewItem { commit, message, merged }>, dropped }` : sans toucher au dépôt, reproduit les messages finaux (reword, concaténation `squash` à la git, `fixup` qui ignore le message, `drop`).
- `rebase_interactive(dir, base, &todo)` lance `git rebase --interactive --no-autosquash <base>` : `GIT_SEQUENCE_EDITOR` est un script POSIX qui recopie la todo list fournie dans `<git-dir>/uf-rebase/todo` ; `GIT_EDITOR` consomme une file de messages `reword` (marqueur du sujet d'origine pour ne pas prendre le message rouvert par `--continue` après un conflit ; les messages combinés par `squash` sont acceptés tels que git les propose).
- En conflit, git reste en opération (`operation() == Some("rebase")`, `unmerged()`), la commande renvoie `git-failed` ; `operate` (plan 36) fusionne champ par champ et `proceed` poursuit avec l'éditeur du plan. `proceed` et `abort` nettoient `<git-dir>/uf-rebase` quand le rebase se termine.
- `rebase_preview` et `rebase_interactive` valident le plan : chaque commit de la plage exactement une fois, pas de squash/fixup en premier, message `reword` non vide. Codes : `git-rebase-unknown-commit`, `git-rebase-duplicate-commit`, `git-rebase-incomplete`, `git-rebase-squash-first`, `git-rebase-empty-message`, `git-rebase-in-progress` (`locales/*/errors.ftl`).
- L'annulation reste celle du plan 37 : le reflog d'un rebase interactif se restaure par `undo_preview` / `undo` (`git reset --keep`).

### Blame sémantique (`crates/uf-core/src/git_semantic.rs`)
- `FieldVersion { commit, author, date, message, value }` et `field_blame(root, item_id, path) -> Result<Vec<FieldVersion>, CoreError>`, la modification la plus récente en tête.
- L'élément est retrouvé à HEAD par son `id` dans les YAML, puis `item_history` suit ses renommages/déplacements par ULID. Chaque version est comparée à son premier parent par `semantic::diff` (`uf-store`) ; un changement est retenu s'il touche le champ, un descendant (`headers[X].value`) ou son parent (`headers[X]` quand le champ est ajouté).
- Le chemin accepte clés et éléments nommés (`headers[Authorization].value`, suffixe `#2` des noms en double) ; la valeur est le rendu sémantique du champ après le commit, vide s'il a disparu. `version-not-found` si l'identifiant est inconnu.
- Accès : `uf_core::git_semantic::field_blame` ; les types sont exposés aux bindings (`FieldVersion`).

### UI et IPC
- Quatre commandes Tauri : `git_rebase_plan`, `git_rebase_preview`, `git_rebase_interactive` (enveloppée par `git_semantic::operate`, donc résolution sémantique des conflits puis poursuite), `field_blame` ; `collect_commands!`, types `TodoItem`/`TodoAction`/`RebasePreview`/`FieldVersion` enregistrés pour `packages/ui/src/bindings.ts` (les deux bindings régénérés par `UF_UPDATE_GENERATED=1 cargo test -p uf-desktop --test bindings`).
- `Transport` + transport Tauri : `gitRebasePlan`, `gitRebasePreview`, `gitRebaseInteractive`, `fieldBlame` ; mocks de `testing.ts` complétés.
- Onglet « Rebase interactif » (`packages/ui/src/git/GitRebase.tsx`) : base (datalist branches/distants/commits), liste des commits, glisser-déposer HTML5 et boutons Monter/Descendre au clavier, menu par commit (pick, squash, fixup, reword avec saisie du message, drop), aperçu du résultat (messages, commits fusionnés, supprimés), confirmation puis exécution ; un conflit bascule vers l'onglet Conflits.
- Blâme : bouton « Historique du champ » à côté de l'URL (`RequestBar`), sur chaque ligne d'en-tête (`KeyValueTable`) et sur les en-têtes `scripts.preRequest` / `scripts.postResponse` (assertions comprises) ; `FieldBlameDialog` montre « Modifié par X dans <commit> », la date, le message, la valeur et permet de remonter/descendre les versions. Clés Fluent fr/en/es.
- `GitDialog` gagne l'onglet « Rebase interactif » ; aucune nouvelle clé hors `git.ftl` / `errors.ftl`.

### Tests
- `crates/uf-git/tests/rebase.rs` (8 tests) : plan, aperçu, équivalence avec `git rebase -i` (arbre + messages), reword/fixup, conflit puis `--continue` et `--abort`, message `reword` en attente après un conflit, annulation par reflog, plans invalides.
- `crates/uf-core/tests/git_semantic.rs` : 2 tests ajoutés (blame d'un header après renommage par ULID ; rebase interactif sémantique qui continue sur conflit avec un reword), 10 tests au total.
- `packages/ui/src/tools.test.tsx` : 2 tests ajoutés (blâme d'un champ et navigation entre versions ; onglet de rebase interactif : réordonner, aperçu, supprimer, lancer).
- Vérifié : `cargo fmt --all`, `cargo clippy -p uf-git --all-targets --all-features -- -D warnings`, clippy uf-core/uf-desktop avec `-A clippy::needless_lifetimes` (avertissement préexistant dans `uf-convert`, plan 54), `cargo test -p uf-git`, `cargo test -p uf-core --test git_semantic`, `yarn workspace @u-fetch/ui typecheck`, `yarn workspace @u-fetch/desktop typecheck`, vitest ciblé `tools.test.tsx` (24 tests), contrôle i18n de `xtask` (0 erreur). `yarn workspace @u-fetch/ui test` : 173/174, l'échec restant est préexistant et hors plan (`setting-contracts-failOnMismatch` sans traduction).

## Décisions et écarts
- La todo list fournie doit lister chaque commit de `base..HEAD` une fois : supprimer un commit passe par `Drop` (ou `drop`), pas par son omission. La base n'a pas besoin d'être un ancêtre de HEAD (`rev-list base..HEAD`, sémantique git habituelle d'un `git rebase -i <base>`).
- Le message d'un `squash` est celui de git par défaut (contenu proposé à l'éditeur, accepté tel quel) ; seul `reword` porte un message explicite. L'aperçu reproduit cette concaténation.
- L'éditeur de messages ne consomme le `reword` en attente que si le sujet rouvert correspond au commit à renommer : `git rebase --continue` rouvre le message du commit en conflit, qui ne doit pas prendre le message du suivant.
- `field_blame` renvoie la valeur rendue du champ (`semantic::shown`) ; pour `headers[Authorization]` c'est le YAML de la ligne d'en-tête, pour `headers[Authorization].value` la valeur seule. Un champ inconnu renvoie une liste vide ; un identifiant inconnu, `version-not-found`.
- Pas de commandes CLI ajoutées (le plan les disait facultatives) ; l'API est exposée dans `uf-core::git_semantic`, `uf-git`, l'IPC et l'UI.

## Reste
- Vérification Linux (scripts `sh`, tests) non faite : seuls Windows et les tests automatiques ont tourné.
- Le clic sur une assertion individuelle n'existe pas : le blâme porte sur `scripts.postResponse` (le script qui contient les assertions).
- `yarn workspace @u-fetch/ui test` conserve un échec préexistant hors plan (`setting-contracts-failOnMismatch` sans libellé).
