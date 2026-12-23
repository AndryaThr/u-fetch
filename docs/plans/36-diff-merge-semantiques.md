# 36 : Diff et merge sémantiques

**Phase** P2 · **Statut** fait (Linux à vérifier) · **Dépend de** 03, 21

## But
Diff au niveau du modèle (« header `X-Api-Key` ajouté »), merge à trois voies champ par champ ; u-fetch enregistré comme driver de merge git, pour que ce soit vrai aussi en ligne de commande et en CI.

## À construire

### Diff (`crates/uf-model/src/diff.rs` ou `crates/uf-git/src/semantic/` en partie portable)
- Entrée : deux `Node` (ou deux `Item`) du même type. Comparaison récursive par champ ; listes de `KeyValue`/`Variable`/`FormField` par **clé naturelle** (`name`), pas par position ; réordonner seul = aucun diff.
- Sortie : `Vec<Change { path /*"headers[X-Trace]"*/, kind: Added | Removed | Modified, before, after, text_diff: Option<…> }>` ; champs multilignes (scripts, bodies, docs) avec diff texte imbriqué (`similar`).
- Rendu traduit (`locales/*/diff.ftl`) : « Header `X-Trace` ajouté », « URL : `/v1/users` → `/v2/users` », « Script post-response : 3 lignes modifiées ».
- Utilisé par : panneau Changements, détail d'un commit, comparaison de branches, historique d'un élément ; diff de réponses (plan 39).

### Merge à trois voies
- `merge3(base, ours, theirs) -> MergeResult { merged: Node, conflicts: Vec<Conflict { path, base, ours, theirs }> }` : champs différents → fusion automatique ; même champ modifié des deux côtés avec des valeurs différentes → conflit ; multilignes → diff3 texte (crate `diffy`), conflit localisé à ce champ.
- Propriétés (`proptest`) : idempotent (`merge3(b, x, x) == x`), commutatif sur champs disjoints.

### Driver de merge git
- Binaire : sous-commande cachée `ufetch merge-driver %O %A %B %P` (plan 34) ou petit binaire `ufetch-merge` livré avec l'app ; écrit le résultat dans `%A`, code 0 sans conflit, 1 avec conflit (le fichier contient alors des marqueurs dans les seuls champs en conflit).
- Installation proposée par l'app (paramètre « Git ») : `.gitattributes` de la collection (`*.req.yaml merge=ufetch`, idem pour chaque extension connue, commité) + `git config merge.ufetch.driver "ufetch merge-driver %O %A %B %P"` (config locale du dépôt).

### Résolution dans l'UI
- Vue à trois colonnes par champ en conflit : garder la mienne / la leur / éditer ; puis continuer ou abandonner le merge, le rebase ou le cherry-pick.
- Fichier illisible (marqueurs `<<<<<<<` hors du sous-ensemble YAML) : élément « en conflit » dans l'arbre, éditeur brut, bouton pour relancer le merge sémantique depuis les trois versions (`git show :1:path`, `:2:`, `:3:`).

### Historique d'un élément
- `log` d'un élément suivi à travers les renommages par son `id` (recherche de l'ULID dans les arbres des commits, ou `git log --follow` + vérification de l'id), restauration d'une version.
- Comparer une requête ou une réponse entre deux branches.

## Tests
- Deux branches modifient des champs différents d'une même requête : `git merge` en ligne de commande (driver installé) sans conflit ; même résultat dans l'app.
- `proptest` sur les propriétés du merge.
- Réordonner des headers : diff vide.

## Critères d'acceptation
- [x] Deux branches qui modifient des champs différents d'une même requête fusionnent sans conflit, dans l'app comme avec `git merge` en ligne de commande.
- [x] Le merge est idempotent et commutatif sur des champs disjoints (`proptest`).
- [x] Réordonner des headers ne produit aucun diff sémantique.

## Réalisé
- `crates/uf-store/src/semantic/` (portable, à côté de l'émetteur YAML) : `diff`, `merge_texts`, `merge_file`. `crates/uf-core/src/git_semantic.rs` : driver, conflits, résolution, historique, restauration. `uf-git` : `cat-file --batch`, `ls-files --unmerged`, continuer et abandonner.
- Dans l'app, un merge, un pull ou un `stash pop` en conflit est réglé champ par champ, puis poursuivi si rien ne reste (un rebase, commit après commit). Pas besoin du driver.
- `ufetch merge-driver` : code 0, 1 avec conflit, 129 en cas d'erreur. Le fichier marqué reste du YAML lisible.
- UI : outil Git (modifications, commit, comparaison, fusion et changement de branche, conflits, bouton d'installation du driver) ; « Historique des versions » dans le menu de l'arbre (comparer deux commits ou branches, restaurer).
- Tests : 3 propriétés `proptest` (aussi passées avec 20 000 cas), `crates/uf-core/tests/git_semantic.rs` sur de vrais dépôts, `apps/cli/tests/merge_driver.rs` avec `git merge`.

## Corrigé au passage
- `git status` lisait mal un renommage indexé ; indexer ou annuler échouait pour une collection placée dans un sous-dossier du dépôt.
- Sans identité git, un merge ou un pull échouait là où un commit passait.
- Le bouton « Rafraîchir » de l'outil Git ne rafraîchissait rien.

## Décisions et écarts
- `diffy` pour le diff des textes comme pour leur merge, au lieu de `similar`.
- Le driver est `ufetch`, pas un second binaire. L'installation cherche celui à côté de l'application, puis celui du `PATH`, et refuse s'il n'y en a pas : git laisserait des conflits sans marqueurs.
- Le bouton d'installation est dans l'outil Git, pas dans les paramètres : il vaut pour un dépôt.
- Pendant un rebase, « la mienne » est la version de l'utilisateur, à l'inverse de git.

## Reste
- Pas de marque « en conflit » dans l'arbre : les conflits se voient dans l'outil Git.
- La comparaison d'un exemple de réponse entre deux branches existe dans le cœur, sans écran.
