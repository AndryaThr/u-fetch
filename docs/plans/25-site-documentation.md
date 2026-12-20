# 25 : Site de documentation (contenu et build local)

**Phase** P1 · **Statut** à faire · **Dépend de** 06, 08 · Chaque plan de fonction ajoute ses pages dans son commit. Déploiement : plan 71.

## But
Site statique pré-rendu en/fr/es dans `apps/docs/` (modèle : `turbodl/apps/docs`), contenu de départ, page de téléchargement, schémas JSON à URL stable. Build dans `cargo xtask check`.

## Stack
| Élément | Choix |
|---|---|
| Emplacement | `apps/docs/` (workspace yarn `@u-fetch/docs`) |
| Build | Vite + React + TypeScript ; build SSR + pré-rendu de chaque page en HTML |
| Contenu | Markdown `apps/docs/content/<lang>/` ; `react-markdown` + `remark-gfm` + `rehype-slug` ; coloration `lowlight` |
| Style | Tailwind CSS + `@tailwindcss/typography` ; clair/sombre ; `lucide-react` ; Inter et JetBrains Mono auto-hébergées ; aucun CDN |
| Recherche | `minisearch`, index par langue généré au build |
| SEO | `sitemap.xml`, `robots.txt`, `og-image.png`, `hreflang`, `404.html` ; images du plan 08 |
| Qualité | oxlint, vitest, vérification des liens internes au build |

Scripts racine : `yarn docs:dev`, `yarn docs:build` (→ `apps/docs/dist/`), `yarn docs:preview`. Ajouter `yarn docs:build` à la lane TS de `cargo xtask check`.

Note : ce site utilise React (pas Solid) ; ajuster `.oxlintrc.json` par dossier si besoin, et exclure `apps/docs` de la règle « pas d'import Lucide hors registre » du plan 07.

## Structure du site
| Chemin | Contenu |
|---|---|
| `/`, `/fr/`, `/es/` | Accueil : présentation, comparaison avec Postman, captures, téléchargement |
| `/downloads/` | Lit `downloads/versions.json` (publié au plan 70 ; en local, un exemple commité) : stable et nightly, Windows et Linux, sommes, signatures, instructions |
| `/docs/…` | Documentation |
| `/changelog/` | Généré depuis `CHANGELOG.md` |
| `/schemas/*.json` | Copie de `schemas/` (profile, settings, theme, format) à URL stable |
| `/legal/` | Confidentialité (« aucune donnée collectée, aucune télémétrie »), licences |
| `/app/` | Version web (plans 66, 73) |

## Contenu P1
Démarrer (installation Windows/Linux, première collection, première requête, import depuis Postman), téléchargements, confidentialité. Les autres sections arrivent avec leur plan : protocoles, variables et secrets, auth, scripts (`pm.*`, `uf.*`), automatisations, runner et CI, CLI (une page par commande), git, import/export, serveur MCP, paramètres, format de fichiers (généré depuis les JSON Schemas), version web, FAQ.

## Contrôles du build (`apps/docs/scripts/verify.ts`)
- Fichiers présents : `index.html`, `404.html`, `sitemap.xml`, `robots.txt`, `og-image.png`, `downloads/index.html`, `fr/index.html`, `es/index.html`, `schemas/profile.schema.json` (ce dernier n'existe qu'au plan 34 : le vérifier dès qu'il est généré).
- Même arborescence de `content/` dans les 3 langues.
- Liens internes valides.
- `dist/schemas/*` identiques à `schemas/*`.
- Plus tard : `docs_sync` du CLI (34), clés de paramètres documentées (09), référence du format régénérée.

## Critères d'acceptation
- [ ] `yarn docs:build` produit le site complet dans les trois langues (démarrage, installation, téléchargements, confidentialité).
- [ ] Le build vérifie la présence des fichiers clés (`index.html`, `404.html`, `sitemap.xml`, `robots.txt`, `og-image.png`, `downloads/index.html`, `fr/index.html`, `es/index.html`, `schemas/profile.schema.json`) et échoue s'il en manque un.
- [ ] Liens internes valides ; schémas publiés identiques à ceux du build de l'app.
