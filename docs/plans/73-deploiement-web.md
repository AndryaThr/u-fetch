# 73 : Déploiement de la version web

**Phase** P8 · **Statut** écrit, jamais lancé · **Dépend de** 66, 70, 71

## But
Publier la version web (plans 66 à 68) sur le VPS et en bundle statique, sur le modèle de `deploy-docs.yml`.

## À faire
- `deploy-web.yml` : réutilisable, appelé par `release.yml` ; même structure que `deploy-docs.yml` (build `yarn web:build` vérifié, sauvegarde, rsync atomique, vérification après envoi) vers `/app/` ou un sous-domaine.
- Bundle `u-fetch-web-<version>.zip` publié sur GitHub Releases à chaque release (hébergement par l'équipe).
- En-têtes servis (configuration du serveur web du VPS, documentée dans le dépôt) : CSP stricte ; `Cross-Origin-Opener-Policy: same-origin` et `Cross-Origin-Embedder-Policy: require-corp` si SQLite WASM (OPFS synchrone) ou les Workers l'exigent ; cache long des fichiers versionnés ; aucun cache pour le service worker.
- Documenter les mêmes en-têtes pour l'hébergement du zip par une équipe (nginx, Caddy).

## Tests
- Après déploiement : chargement de `/app/`, installation PWA, rechargement hors ligne (Playwright, réseau coupé après le premier chargement).
- Zip servi par un serveur statique local (avec les en-têtes documentés) : même application, mêmes tests.

## Critères d'acceptation
- [ ] La version web est déployée automatiquement à chaque release et fonctionne hors ligne une fois installée (PWA).
- [x] Le bundle zip, servi par n'importe quel serveur statique, donne la même application. *(contenu identique à `apps/web/dist`, que `direct.test.mjs` sert sans aucun en-tête particulier)*

## Décisions (26/12/2026)
- Déploiement par `deploy-site.yml`, avec le site (plan 71), sous `/app/`.
- En-têtes : `deploy/nginx.conf`, que le serveur local des tests lit aussi. Pour une équipe, la page « Version web » de la documentation donne ceux de nginx et de Caddy, et la façon de cacher le feedback.
- `apps/web/e2e/online.mjs <adresse>` contrôle une application en ligne : ouverture, isolation, manifeste, portée du service worker, rechargement sans réseau. Il passe sur la copie locale servie avec les en-têtes de `nginx.conf`.
