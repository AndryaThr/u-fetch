# 25 : Site de documentation (contenu et build local)

**Phase** P1 · **Statut** fait (générateur statique trilingue avec recherche ; stack React/Vite non reprise, voir « Révision du plan 65 ») · **Dépend de** 06, 08 · Chaque plan de fonction ajoute ses pages dans son commit. Déploiement : plan 71.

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

Note : depuis le plan 77, le site et l'app partagent React, Vite et Tailwind 4 ; la couche de jetons du §7 du plan 77 peut être reprise ici. `apps/docs` reste exclu de la règle « pas d'import Lucide hors registre » du plan 07, car il n'a pas de registre.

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
- [x] `yarn docs:build` produit le site complet dans les trois langues (démarrage, installation, téléchargements, confidentialité).
- [x] Le build vérifie la présence des fichiers clés (`index.html`, `404.html`, `sitemap.xml`, `robots.txt`, `og-image.png`, `downloads/index.html`, `fr/index.html`, `es/index.html` ; `schemas/profile.schema.json` vérifié dès qu'il existe) et échoue s'il en manque un.
- [x] Liens internes valides ; schémas publiés identiques à ceux du build de l'app. 184 liens vérifiés, 7 schémas copiés.
## Écarts (implémentation)
- `apps/docs` est un générateur statique Node sans dépendance (`scripts/build.mjs`, `verify.mjs`, `serve.mjs`) plutôt que le stack React + Vite + Tailwind + react-markdown décrit : le build SSR, le rendu React, la coloration lowlight et la recherche minisearch ne sont pas faits.
- Contenu trilingue : accueil, `docs/getting-started`, `docs/installation`, `downloads`, `legal`, `changelog` ; chaque page a une nav de langue (une arborescence identique est contrôlée par `verify.test.mjs`).
- Build : `dist/index.html`, `fr/index.html`, `es/index.html`, `404.html`, `sitemap.xml`, `robots.txt`, `og-image.png` (copié de `assets/generated/site`), pages `/downloads/`, `/docs/…`, `/legal/`, `/changelog/`, et `dist/schemas/*.schema.json` copiés depuis `schemas/`.
- `verifyDist` contrôle les fichiers clés, chaque lien interne, et l'égalité octet pour octet des schémas ; vérifie `profile.schema.json` seulement s'il est généré (plan 34).
- Scripts racine `docs:dev`, `docs:build`, `docs:preview` ; `yarn docs:build` ajouté à la lane TS de `cargo xtask check`. `yarn typecheck` fait `node --check` sur les scripts, `yarn test` exécute les tests de parité/verify.
- Le contenu P1 mentionne l'import Postman et les téléchargements sans branchement au plan 70. Les pages avancées (protocoles, CLI, git, import/export, format) restent à ajouter au fil des plans.

## Révision du plan 65
- Le générateur statique est gardé : pas de React ni de Vite pour des pages sans état. Il lit le Markdown avec `micromark` (GFM), déjà présent dans le dépôt ; l'ancien lecteur maison ne rendait ni les tableaux, ni les listes numérotées, ni les liens `.md`.
- Recherche : `scripts/search.js`, sans dépendance, sur un `search.json` par langue. Pas de coloration du code.
- Sommaire, thème clair et sombre, `hreflang`, favicon. Une page absente du sommaire, un lien ou une ancre cassés arrêtent le build.
- `/docs/format-reference/` est générée depuis `schemas/` (`scripts/format.mjs`). Les descriptions des schémas sont en français dans le code ; `content/format.json` les traduit, et une traduction manquante arrête le build.
- Guides ajoutés : requêtes, variables, authentification, scripts, automatisations, protocoles, mock, Git, import et export, paramètres, questions, et le passage depuis Postman, Insomnia, Bruno et SoapUI.
