# 36 : Diff et merge sémantiques

> Les diffs se lisent au niveau du modèle (« header `X-Api-Key` ajouté ») et non ligne à ligne. Le merge à trois voies se fait **champ par champ** : seuls les vrais conflits remontent. u-fetch s'enregistre comme driver de merge git, pour que ce soit vrai même hors de l'app.

**Phase :** P2 · **Dépend de :** [03](03-format-fichiers.md), [21](21-git-base.md)

## Diff sémantique
1. Les deux versions sont parsées et transformées en IR (`uf-model`).
2. Comparaison par champ ; les listes par **clé naturelle** (nom du header, du paramètre, de la variable) et non par position.
3. Affichage : « Header `X-Trace` ajouté », « URL : `/v1/users` → `/v2/users` », « Script post-response : 3 lignes modifiées » (diff texte imbriqué).
4. Utilisé partout : panneau Changements, détail d'un commit, comparaison de branches, historique d'un élément. Le même moteur sert au diff de réponses (plan 39).

## Merge
- **Driver de merge git** pour `*.req.yaml` et les autres extensions, via `.gitattributes` + `git config merge.ufetch.driver` (installation proposée par l'app, paramètre « Git »). Le merge est sémantique **en ligne de commande et en CI**.
- Merge à trois voies sur l'IR : deux modifications de **champs différents** fusionnent automatiquement ; conflit seulement si le **même champ** a changé des deux côtés.
- Champs multilignes (scripts, bodies, docs) : merge texte diff3, conflit localisé à ce champ.
- **Interface de résolution** : vue à trois colonnes par champ en conflit, « garder la mienne / la leur / éditer » ; puis continuer ou abandonner le merge, le rebase ou le cherry-pick.
- Fichier illisible pendant un conflit (marqueurs `<<<<<<<`) : élément « en conflit » dans l'arbre, éditeur brut, aide pour revenir au merge sémantique.

## Historique d'un élément
- `log` suivi à travers les renommages (grâce à l'id ULID), restauration d'une version.
- Comparer une requête ou une réponse entre deux branches.

## Critères d'acceptation
- [ ] Deux branches qui modifient des champs différents d'une même requête fusionnent sans conflit, dans l'app comme avec `git merge` en ligne de commande.
- [ ] Le merge est idempotent et commutatif sur des champs disjoints (`proptest`).
- [ ] Réordonner des headers ne produit aucun diff sémantique.
