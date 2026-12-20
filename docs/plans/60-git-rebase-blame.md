# 60 : Git : rebase interactif et blame sémantique

> Les deux dernières pièces du gestionnaire git : réorganiser des commits dans une liste, et savoir qui a modifié un champ en dernier.

**Phase :** P4 · **Dépend de :** [36](36-diff-merge-semantiques.md), [37](37-git-gestionnaire-avance.md)

## Périmètre
- **Rebase interactif** : liste des commits à réordonner par glisser-déposer, fusionner (squash/fixup), renommer, supprimer ; aperçu du résultat ; reprise ou abandon en cas de conflit (résolution sémantique) ; annulation par reflog.
- **Blame sémantique** : sur un champ d'une requête (URL, header, assertion…), « qui l'a modifié en dernier, dans quel commit, avec quel message » ; navigation vers les versions précédentes du champ.

## Critères d'acceptation
- [ ] Un rebase interactif qui réordonne et fusionne des commits donne le même résultat que `git rebase -i`.
- [ ] Le blame d'un header renvoie le bon commit même après des renommages du fichier.
