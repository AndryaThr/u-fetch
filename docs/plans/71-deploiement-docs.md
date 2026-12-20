# 71 : Déploiement du site de documentation

> Déployer sur le VPS le site du plan [25](25-site-documentation.md), par GitHub Actions, **comme les sites de turbodl et de vault pass** : workflow réutilisable, build vérifié avant envoi, rsync atomique, sauvegarde pour revenir en arrière.

**Phase :** P8 · **Dépend de :** [25](25-site-documentation.md), [70](70-release-publication.md)

## `deploy-docs.yml` (repris de turbodl)
- Workflow **réutilisable** (`workflow_call`, entrée `ref`) appelé par `release.yml` (site du tag) et `nightly.yml` (site de `main`). Groupe de concurrence `deploy-docs-vps`.
- Étapes :
  1. Checkout de la `ref`, Node 22, `yarn install --immutable`.
  2. **Build** (typecheck + build + pré-rendu, `yarn docs:build`) avec `SITE_URL`. Un build cassé n'atteint jamais le serveur.
  3. **Vérification des fichiers générés** (la liste du plan 25).
  4. SSH via `.github/actions/vps-ssh` (`VPS_PASSWORD` lu par `sshpass -e`, jamais en ligne de commande).
  5. Contrôles du serveur : `rsync` présent, dossier cible accessible en écriture.
  6. **Sauvegarde** du site courant dans `~/u-fetch-backup`.
  7. **Envoi** `rsync -rlt --omit-dir-times --delete --delay-updates`, en excluant `.well-known` et en protégeant `downloads/<version>/`, `downloads/versions.json` et les médias (propriété de `package.yml`).
  8. Vérification des fichiers clés sur le serveur ; résumé dans `GITHUB_STEP_SUMMARY`.
- Chemin : `/var/www/u-fetch` (`DEPLOY_PATH`) ; domaine dans `SITE_URL`.

> **À trancher :** turbodl utilise un mot de passe (`sshpass`). Une clé SSH dédiée au déploiement serait plus sûre.

## Critères d'acceptation
- [ ] Le site est déployé automatiquement à la release et au nightly, dans les trois langues.
- [ ] Un build en échec ou un fichier clé manquant bloque le déploiement sans toucher au site en ligne.
- [ ] Revenir à la version sauvegardée prend une commande.
- [ ] Les paquets publiés dans `downloads/` ne sont jamais supprimés par un déploiement.
