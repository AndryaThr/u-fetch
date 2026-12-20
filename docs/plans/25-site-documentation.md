# 25 : Site de documentation (contenu et build local)

> La documentation utilisateur est un **site web** en anglais, français et espagnol, sur le modèle des sites de turbodl et de vault pass. Ce plan livre le site, son contenu de départ et son build local ; il sert aussi la page de téléchargement et les schémas JSON. Le déploiement sur le VPS vient en fin de projet (plan [71](71-deploiement-docs.md)).

**Phase :** P1 · **Dépend de :** [06](06-i18n.md), [08](08-icones-images.md) · Chaque plan de fonction ajoute ses pages dans sa PR.

## 1. Stack (reprise de `turbodl/apps/docs`)
| Élément | Choix |
|---|---|
| Emplacement | `apps/docs/` |
| Build | Vite + React + TypeScript ; **pré-rendu** de toutes les pages en HTML statique (build SSR + prerender) |
| Contenu | Markdown dans `apps/docs/content/<lang>/` (`en`, `fr`, `es`) ; `react-markdown` + `remark-gfm` + `rehype-slug` ; `highlight.js` / `lowlight` |
| Style | Tailwind CSS + `@tailwindcss/typography` ; thèmes clair et sombre, **Lucide** (`lucide-react`), polices de l'app auto-hébergées (Inter, JetBrains Mono), sans CDN |
| Recherche | `minisearch`, index par langue généré au build, côté client |
|| SEO | `sitemap.xml`, `robots.txt`, `og-image.png`, `hreflang`, `404.html` ; favicon, image de partage et captures d'écran fournies par le plan [08](08-icones-images.md) ||
| Qualité | `oxlint`, `vitest`, vérification des liens internes au build |

**En local :** `yarn docs:dev` (serveur de développement), `yarn docs:build` (build + pré-rendu dans `apps/docs/dist/`), `yarn docs:preview` (sert le build). Le build fait partie de `cargo xtask check`.

## 2. Structure du site
| Chemin | Contenu |
|---|---|
| `/` (`/fr/`, `/es/`) | Accueil : présentation, comparaison avec Postman, captures, téléchargement |
| `/downloads/` | Alimentée par `downloads/versions.json` (publié par le plan 70) : stable et nightly, Windows et Linux, sommes, signatures, instructions par format. En local, un `versions.json` d'exemple |
| `/docs/…` | Documentation (§3) |
| `/changelog/` | Généré depuis `CHANGELOG.md` |
| `/schemas/*.json` | `profile`, `settings`, `theme` et schémas du format, **à URL stable** pour les clés `$schema` |
| `/legal/` | Confidentialité (« aucune donnée collectée, aucune télémétrie ») et licences, sur le modèle de vault pass |
| `/app/` | Version web (plan 66), déployée par son propre workflow (plan 73) |

## 3. Plan de la documentation
P1 livre : **Démarrer** (installation Windows/Linux, première collection, première requête, import depuis Postman), téléchargements, confidentialité. Les autres sections sont ajoutées par les plans qui livrent la fonction : requêtes par protocole, variables et secrets, auth, scripts (`pm.*`, `uf.*`), automatisations, runner et CI, CLI (une page par commande), git, import/export (guides de migration), serveur MCP, paramètres, format de fichiers (**généré depuis les JSON Schemas**), version web, FAQ.

**Synchronisation vérifiée par `cargo xtask check` :** options du CLI documentées dans les trois langues (`docs_sync`, plan 34) ; clés de paramètres documentées ; référence du format régénérée ; **même arborescence dans les trois langues**.

## Critères d'acceptation
- [ ] `yarn docs:build` produit le site complet dans les trois langues (démarrage, installation, téléchargements, confidentialité).
- [ ] Le build vérifie la présence des fichiers clés (`index.html`, `404.html`, `sitemap.xml`, `robots.txt`, `og-image.png`, `downloads/index.html`, `fr/index.html`, `es/index.html`, `schemas/profile.schema.json`) et échoue s'il en manque un.
- [ ] Liens internes valides ; schémas publiés identiques à ceux du build de l'app.
