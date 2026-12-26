# 71 : Déploiement du site de documentation

**Phase** P8 · **Statut** écrit, jamais lancé · **Dépend de** 25, 70 · Modèle : `deploy-docs.yml` de turbodl et vault pass.

## But
Déployer le site du plan 25 sur le VPS par GitHub Actions : build vérifié avant envoi, rsync atomique, sauvegarde pour revenir en arrière.

## `deploy-docs.yml`
- Réutilisable (`workflow_call`, entrée `ref`), appelé par `release.yml` (site du tag) et `nightly.yml` (site de `main`) ; concurrence `deploy-docs-vps`.
- Étapes :
  1. Checkout de `ref`, Node 22, `yarn install --immutable`.
  2. `yarn docs:build` (typecheck + build + pré-rendu) avec `SITE_URL`. Build cassé → rien n'est envoyé.
  3. Vérification des fichiers générés (liste du plan 25).
  4. SSH via `.github/actions/vps-ssh` (`VPS_PASSWORD` lu par `sshpass -e`, jamais en ligne de commande).
  5. Contrôles serveur : `rsync` présent, dossier cible inscriptible.
  6. Sauvegarde du site courant dans `~/u-fetch-backup`.
  7. `rsync -rlt --omit-dir-times --delete --delay-updates`, en excluant `.well-known` et en protégeant `downloads/<version>/`, `downloads/versions.json` et les médias (propriété de `package.yml`).
  8. Vérification des fichiers clés sur le serveur ; résumé dans `GITHUB_STEP_SUMMARY`.
- Chemin `DEPLOY_PATH=/var/www/u-fetch` ; domaine dans `SITE_URL`.
- Retour arrière : script `scripts/restore-docs.sh` (une commande : rsync de `~/u-fetch-backup` vers `DEPLOY_PATH`).

## À trancher
turbodl utilise un mot de passe (`sshpass`) ; une clé SSH dédiée au déploiement serait plus sûre.

## Critères d'acceptation
- [ ] Le site est déployé automatiquement à la release et au nightly, dans les trois langues.
- [ ] Un build en échec ou un fichier clé manquant bloque le déploiement sans toucher au site en ligne.
- [ ] Revenir à la version sauvegardée prend une commande.
- [ ] Les paquets publiés dans `downloads/` ne sont jamais supprimés par un déploiement.

## Décisions (26/12/2026)
- **Un seul workflow, `deploy-site.yml`**, pour le site, `/app/`, `/admin/` et `u-fetch-api` (plans 73 et 80). Depuis le plan 81, une seule commande construit les trois premiers dans un même dossier : deux workflows se supprimeraient leurs fichiers.
- **Pas de déploiement la nuit** : le site décrirait des fonctions absentes des paquets publiés, et le serveur changerait sans version. Le site se déploie avec une version, ou seul depuis `release.yml` avec une étiquette existante.
- **Ordre** : construction et vérifications, puis serveur (retour automatique s'il ne répond pas), puis site, puis contrôle en ligne avec `apps/web/e2e/online.mjs`.
- **Clé SSH dédiée** au lieu du mot de passe de turbodl. L'utilisateur `deploy` n'a qu'un droit de root : lancer `u-fetch-update-api`, sans argument.
- **Retour arrière** : `ssh <vps> sh -s < deploy/restore-site.sh`.
- La page de téléchargement est construite avec le `versions.json` du serveur, lu au début du déploiement.
