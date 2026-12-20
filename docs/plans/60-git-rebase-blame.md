# 60 : Git : rebase interactif et blame sémantique

**Phase** P4 · **Statut** à faire · **Dépend de** 36, 37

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
- [ ] Un rebase interactif qui réordonne et fusionne des commits donne le même résultat que `git rebase -i`.
- [ ] Le blame d'un header renvoie le bon commit même après des renommages du fichier.
