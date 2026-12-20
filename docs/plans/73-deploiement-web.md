# 73 : Déploiement de la version web

> Publier la version web (plans 66 à 68) sur le VPS et en bundle statique, sur le modèle du déploiement de la documentation.

**Phase :** P8 · **Dépend de :** [66](66-web-socle.md), [70](70-release-publication.md), [71](71-deploiement-docs.md)

## Périmètre
- **`deploy-web.yml`** : workflow réutilisable appelé par `release.yml`, même structure que `deploy-docs.yml` (build vérifié, sauvegarde, rsync atomique, vérification après envoi), vers `/app/` ou un sous-domaine.
- **Bundle** `u-fetch-web-<version>.zip` publié sur GitHub Releases à chaque release, pour un hébergement par l'équipe.
- En-têtes servis : CSP stricte, `Cross-Origin-Opener-Policy` / `Cross-Origin-Embedder-Policy` si SQLite WASM ou les Workers l'exigent, cache long des fichiers versionnés, pas de cache pour le service worker.

## Critères d'acceptation
- [ ] La version web est déployée automatiquement à chaque release et fonctionne hors ligne une fois installée (PWA).
- [ ] Le bundle zip, servi par n'importe quel serveur statique, donne la même application.
