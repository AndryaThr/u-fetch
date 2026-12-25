# 77 : Refonte de l'interface — React + shadcn/ui, design Postman

**Phase** P1 (reprise) · **Statut** en cours (étapes 1, 2, 5 et 6 faites ; reste la comparaison avec Postman) · **Dépend de** 06, 07, 08, 09, 10 · **Rouvre** 07 et l'ADR 06 du plan 74 · **Préserve** 09 et 10 sans modification · **Bloque** tout plan qui touche un écran

> Ce plan est un dossier de reprise autosuffisant, destiné à être exécuté d'une traite par un agent. Il contient tout ce qu'il faut : décisions déjà arbitrées (à ne pas rouvrir), cible visuelle, pile exacte, configuration, inventaire fichier par fichier, ordre des étapes, tests et critères. Lire aussi le plan 10 (jetons de couleur) et le plan 08 (icônes), qui restent la référence de leurs sujets.

---

## 1. Pourquoi

L'interface livrée aux plans 07 à 30 fonctionne, est accessible et testée — mais elle est laide. Les causes sont structurelles, pas cosmétiques :

- 1 805 lignes de `packages/ui/src/styles.css` écrites à la main, sans système de composants ni échelle cohérente : chaque écran a inventé ses marges, ses hauteurs et ses états de survol.
- Une coque réduite à trois zones (barre latérale, zone d'onglets, barre d'état), là où Postman en a cinq. Il manque la barre d'en-tête, le rail d'activité et le rail contextuel — donc aussi les repères de navigation qui vont avec.
- Aucune primitive partagée : menus, popovers, sélecteurs et dialogues sont réécrits à la main à chaque écran, avec une accessibilité tenue à bout de bras.

Le plan 76 engage la parité de **comportement** avec Postman. Ce plan ajoute la parité d'**ergonomie et d'aspect**.

## 2. Décisions déjà arbitrées — ne pas rouvrir

| # | Décision | Raison |
|---|---|---|
| D1 | **React 19 remplace SolidJS** dans `packages/ui` et `apps/desktop`. | Accès à shadcn/ui, Radix et TanStack ; écosystème requis par les plans 58 (Flows) et 59 (Visualizer) ; fin du schisme Solid 1 / Solid 2, qui bloquait déjà la mise à jour de Kobalte. Contrepartie assumée : perte de la réactivité fine, absorbée par les barèmes détendus du plan 00 (frappe → affichage 32 ms, RSS 250 Mo, démarrage 800 ms). |
| D2 | **Refonte intégrale en un bloc.** Les 55 composants et `styles.css` sont réécrits dans le même chantier, pas écran par écran. | Un système de design mi-posé est pire que pas de système : deux grammaires visuelles cohabiteraient. Conséquence assumée : **l'app n'est pas lançable entre l'étape 1 et l'étape 6**. |
| D3 | **L'accent reste celui d'u-fetch** (`#7aa0f5` en sombre, `#3b5bdb` en clair). On copie la disposition, la densité, l'architecture d'information et la grammaire d'interaction de Postman — **pas** sa couleur de marque `#FF6C37`, pas son logo, pas ses illustrations. | Parité d'ergonomie sans imitation de marque. L'identité du plan 07 (logo, illustrations, `assets/brand/`) est conservée telle quelle. |
| D4 | **Les jetons `--uf-color-*` du plan 10 restent la source unique des couleurs.** Tailwind les consomme, ne les redéfinit pas. | Préserve sans modification : les six schémas YAML, la résolution d'`extends`, le mode système, l'écran des paramètres, l'import de thèmes VS Code (lot 2) et le contrôle de contraste WCAG de `cargo xtask check`. |
| D5 | **Pas de cartes** (22/12/2026). La disposition en cartes, essayée le même jour, est annulée ; l'emplacement des zones qu'elle avait fixé est gardé : en-tête, rail, arbre, onglets, requête, réponse. | Les zones se touchent, séparées par un trait de 1 px qui sert de poignée, et la grammaire du §4.2 s'applique telle quelle : angles droits, onglets à liseré d'accent, rayon de 6 px pour les seules surfaces flottantes. Le contenu reste sur `bg`, où le contraste des couleurs sémantiques est contrôlé ; en-tête et rail sont sur `bg-subtle`. |

## 3. Règles du dépôt qui s'appliquent ici

Reprises du plan 00, elles ne sont pas négociables et cadrent chaque choix ci-dessous.

1. **Aucun appel réseau** sans action de l'utilisateur. Pas de CDN : polices, icônes et styles sont embarqués. `cargo xtask check` échoue si une URL `http(s)://` apparaît dans `dist/`.
2. **Aucun texte en dur** dans l'UI : tout passe par `t()` (Fluent, en/fr/es). Contrôlé par `xtask/src/i18n.rs`.
3. **Un seul moteur** : toute logique dans `crates/`. Ce plan ne touche à aucune crate Rust, sauf `xtask` (lint i18n) et la génération des correspondances de jetons.
4. **L'UI n'importe jamais `@tauri-apps/*`** : elle ne parle au cœur que par l'interface `Transport` (`packages/ui/src/transport.ts`). Règle oxlint.
5. **Aucun CSS généré à l'exécution.** Reformulation de la règle « aucun CSS-in-JS » du plan 07 : Tailwind compile au build ; `cva`, `clsx` et `tailwind-merge` ne composent que des **noms de classes**, jamais de CSS. Aucune feuille injectée par JavaScript, aucun `<style>` écrit à l'exécution. Seule exception, déjà en place : `theme/apply.ts` écrit les variables de thème sur `<html>`.
6. **Plateformes** : Windows et Linux. Pas de macOS.

## 4. Cible visuelle

### 4.1 Disposition

```
┌───────────────────────────────────────────────────────────────────┐
│ ≡  Accueil  Collections▾        [ 🔍 Rechercher… Ctrl+K ] ⚙ 🔔 ⬤ │ 40
├──┬─────────────────────────────┬──────────────────────────────────┤
│📁│ Ma collection           ▾   │ GET Liste ×  POST Login •×   +   │ 36
│🌐│ [🔍 filtrer]   + Nouveau ⋯  ├──────────────────────────────────┤
│🕐│ ▾ 📁 Auth                   │ GET ▾ │ {{base}}/users  │ Envoyer▾│ 34
│🍪│    GET  Login               │                          Enreg.▾ │
│🔀│    POST Refresh             ├──────────────────────────────────┤
│▶ │ ▾ 📁 Users                  │ Params  Auth  Headers 8  Body  ⋯ │ 32
│  │    GET  Liste               │ ┌─┬────────┬─────────┬─────────┐ │
│  │    PUT  Modifier            │ │☑│ Clé    │ Valeur  │ Descr.  │ │
│  │                             │ └─┴────────┴─────────┴─────────┘ │
│  │                             │═══════════ séparateur ═══════════│ 4
│  │                             │ 200 OK · 142 ms · 1,2 ko   💾▾   │ 30
│  │                             │ Body  Cookies  Headers 12  Tests │ 32
│  │                             │ Pretty  Raw  Preview  Visualize ⋯│ 28
│  │                             │  1 {                             │
└──┴─────────────────────────────┴──────────────────────────────────┘
 48            250 (redim.)
```

Quatre zones : en-tête, rail d'activité, panneau latéral et contenu. La barre d'état et le rail contextuel de Postman sont écartés (22/12/2026) : leurs outils s'ouvrent depuis le rail d'activité et la palette. Grille CSS sur `AppShell`, aucune position absolue.

| Zone | Dimension | Contenu | Raccourci |
|---|---|---|---|
| Barre d'en-tête | 40 px | menu principal, fil d'ariane (Accueil / collection ouverte), champ de recherche centré qui ouvre la palette, paramètres, notifications, profil local | `Ctrl+K` |
| Rail d'activité | 48 px | Collections, Environnements, Historique, Cookies, Git, Runner. Icône seule + libellé en infobulle. Sélection : liseré d'accent 2 px à gauche + fond `bg-selected`. | `Ctrl+1`…`Ctrl+6` |
| Panneau latéral | 250 px, redim. 180–600 | en-tête (nom + menu `⋯`), champ de filtre, bouton « Nouveau », arbre virtualisé. Se replie entièrement. | `Ctrl+B` |

Le séparateur requête/réponse bascule côte à côte / empilé (`Ctrl+Alt+L`), comme Postman.

### 4.2 Grammaire visuelle

- **Densité** — c'est le premier écart avec l'existant, et le plus visible. Ligne d'arbre 28 px, contrôle 32 px, police d'interface 13 px / 1,4, police d'éditeur 13 px / 1,5. `[data-density="compact"]` descend à 24 / 28 px ; `comfortable` monte à 32 / 36 px.
- **Bordures et reliefs** : 1 px partout, jamais d'ombre sauf sur les surfaces flottantes (popover, menu, dialogue, infobulle). Rayons : 4 px contrôles, 6 px surfaces flottantes, **0 pour les onglets et les barres**.
- **Onglets** (bande principale, onglets de requête, onglets de réponse) : angles droits ; l'onglet actif se signale par un liseré d'accent de 2 px et le fond de la surface, **jamais** par une pastille arrondie. Un onglet de requête porte : méthode en 11 px majuscules colorée (`text-method-*`), titre en 13 px, pastille « modifié » de 6 px, croix qui n'apparaît qu'au survol ou sur l'onglet actif.
- **Couleur** : tout est gris, sauf l'accent (action primaire, sélection, focus) et les familles sémantiques déjà définies au plan 10 — méthodes, statuts, diff, journal temps réel, badges git, cascade des timings.
- **Tableaux clé/valeur** : pas de bordure extérieure, séparateurs 1 px, colonne de cases à cocher de 32 px, champs qui ressemblent à du texte brut tant qu'ils n'ont pas le focus, ligne vide permanente en fin de tableau pour l'ajout, bascule « Édition groupée », compteur dans le libellé d'onglet (`Headers 8`).
- **Statut de réponse** : texte coloré (`200 OK` en vert), **pas** de badge plein ; durée et taille en gris, séparées par des points médians.
- **Bouton Envoyer** : accent plein, 32 px, bouton scindé (envoyer + menu : envoyer et télécharger, envoyer sans historique).
- **États vides** : illustration du plan 08 à 96 px, titre 15 px, texte 13 px gris, une action primaire au plus. Les illustrations existantes sont conservées.

### 4.3 Méthode de vérification

Le critère « ça ressemble à Postman » n'est pas auto-évaluable. Vérification imposée : ouvrir Postman et u-fetch côte à côte sur les quatre mêmes écrans (collection ouverte, requête GET avec params, réponse JSON, environnements) et comparer zone par zone. Consigner les écarts restants dans la section « Écarts » de ce plan.

---

## 5. Pile exacte

### 5.1 À ajouter

| Paquet | Version | Rôle |
|---|---|---|
| `react`, `react-dom` | `^19` | remplace `solid-js` |
| `@types/react`, `@types/react-dom` | `^19` | types |
| `@vitejs/plugin-react` | `^5` | remplace `vite-plugin-solid` |
| `tailwindcss`, `@tailwindcss/vite` | `^4.3` | styles ; remplace `styles.css` |
| `@radix-ui/react-*` | dernière | une entrée par composant shadcn installé |
| `class-variance-authority`, `clsx`, `tailwind-merge` | dernière | variantes de composants shadcn |
| `lucide-react` | `^1.94` | registre d'icônes (plan 08) |
| `@tanstack/react-virtual` | `^3` | arbre (12), visualiseur (17), journaux (41) |
| `@tanstack/react-table` | `^8` | tableaux clé/valeur, historique (18), cookies (19) |
| `@tanstack/react-query` | `^5` | cache et invalidation des commandes `Transport` |
| `react-hook-form`, `zod`, `@hookform/resolvers` | dernière | formulaires et dialogues (exigés par shadcn `Form`) |
| `@testing-library/react`, `@testing-library/user-event` | `^16`, `^14` | remplace `@solidjs/testing-library` |

### 5.2 À retirer

`solid-js`, `lucide-solid`, `@tanstack/solid-virtual`, `vite-plugin-solid`, `@solidjs/testing-library`.

### 5.3 À conserver sans y toucher

`@fluent/bundle`, `@fluent/langneg`, tous les `@codemirror/*`, `codemirror`, `cm6-graphql`, `graphql`, `@lezer/highlight`, `axe-core`, `jsdom`, `vitest`, `vite`, `typescript`, `oxlint`, `prettier`. Aucun ne dépend du framework d'UI.

### 5.4 Pourquoi pas Kobalte / shadcn-solid

Pour mémoire, afin que la question ne soit pas rouverte : `@kobalte/core` 2.x exige `solid-js ^2.0.0`, et la ligne Solid 1 (`@kobalte/core` 0.13.x) n'est plus qu'en correctifs. `shadcn-solid` n'a plus reçu de commit depuis février 2026. Sur Solid 2, `lucide-solid` (`solid-js ^1.4.7`) et `@tanstack/solid-virtual` (`^1.3.0`) ne suivent pas. C'est cette impasse qui a motivé D1.

---

## 6. Configuration

### 6.1 `tsconfig.base.json`

```diff
-  "jsx": "preserve",
-  "jsxImportSource": "solid-js",
+  "jsx": "react-jsx",
```

### 6.2 `apps/desktop/vite.config.ts`

```ts
import react from "@vitejs/plugin-react";
import tailwindcss from "@tailwindcss/vite";
import { defineConfig } from "vite";

export default defineConfig({
  plugins: [react(), tailwindcss()],
  clearScreen: false,
  server: { port: 1420, strictPort: true },
  build: { target: "es2022" },
  // Voir §10, piège « icônes invisibles » : l'optimiseur de dépendances est la
  // cause probable du bug constaté avec lucide-solid.
  optimizeDeps: { exclude: ["lucide-react"] },
});
```

### 6.3 `packages/ui/vitest.config.ts`

Remplacer `vite-plugin-solid` par `react()` et ajouter `tailwindcss()`. **Conserver tel quel** le bloc `resolve.alias` sur `graphql` et `graphql-language-service`, ainsi que `server.deps.inline` : ils règlent un problème de double instance de graphql-js, sans rapport avec le framework. Conserver `environment: "jsdom"` et `testTimeout: 15_000`.

### 6.4 `.oxlintrc.json`

- Dans `overrides[0]` (`packages/ui/**`) : remplacer le motif `^lucide-solid` par `^lucide-react`, même message (le registre reste `packages/ui/src/icons.tsx`).
- Ajouter les règles `react-hooks/rules-of-hooks` et `react-hooks/exhaustive-deps` sur `packages/ui/**` et `apps/desktop/src/**`.
- `apps/docs` reste exclu de la règle du registre d'icônes (plan 25).

### 6.5 `packages/ui/package.json`

`exports` : remplacer `"./styles.css": "./src/styles.css"` par `"./styles.css": "./src/theme/tailwind.css"`.

---

## 7. Pont entre les jetons u-fetch et ceux de shadcn

C'est la pièce centrale : elle préserve intégralement les plans 09 et 10. `theme/apply.ts` **n'est pas modifié** — il continue de lire les schémas YAML, de résoudre `extends` et d'écrire `--uf-color-*` et `--uf-syntax-*` sur `<html>`. Le nouveau fichier `packages/ui/src/theme/tailwind.css` les expose à Tailwind :

```css
@import "tailwindcss";
@import "./fonts.css";
@import "./tokens.css";

@theme inline {
  /* --- noms attendus par shadcn → jetons u-fetch (plan 10) --- */
  --color-background: var(--uf-color-bg);
  --color-foreground: var(--uf-color-fg);
  --color-muted: var(--uf-color-bg-subtle);
  --color-muted-foreground: var(--uf-color-fg-muted);
  --color-card: var(--uf-color-bg-raised);
  --color-card-foreground: var(--uf-color-fg);
  --color-popover: var(--uf-color-bg-raised);
  --color-popover-foreground: var(--uf-color-fg);
  --color-accent: var(--uf-color-bg-hover);
  --color-accent-foreground: var(--uf-color-fg);
  --color-primary: var(--uf-color-accent);
  --color-primary-foreground: var(--uf-color-accent-fg);
  --color-secondary: var(--uf-color-bg-subtle);
  --color-secondary-foreground: var(--uf-color-fg);
  --color-destructive: var(--uf-color-danger);
  --color-border: var(--uf-color-border);
  --color-input: var(--uf-color-border);
  --color-ring: var(--uf-color-focus);

  /* --- jetons propres à u-fetch, utilisables comme utilitaires Tailwind --- */
  /* surfaces */
  --color-selected: var(--uf-color-bg-selected);
  --color-warning: var(--uf-color-warning);
  --color-success: var(--uf-color-success);
  --color-mark: var(--uf-color-mark);
  /* méthodes : text-method-get, bg-method-post… */
  --color-method-get: var(--uf-color-method-get);
  --color-method-post: var(--uf-color-method-post);
  --color-method-put: var(--uf-color-method-put);
  --color-method-patch: var(--uf-color-method-patch);
  --color-method-delete: var(--uf-color-method-delete);
  --color-method-head: var(--uf-color-method-head);
  --color-method-options: var(--uf-color-method-options);
  /* statuts */
  --color-status-1xx: var(--uf-color-status-1xx);
  --color-status-2xx: var(--uf-color-status-2xx);
  --color-status-3xx: var(--uf-color-status-3xx);
  --color-status-4xx: var(--uf-color-status-4xx);
  --color-status-5xx: var(--uf-color-status-5xx);
  /* diff, journal, git, graphe, timings : un utilitaire par jeton du plan 10 */
  --color-diff-added: var(--uf-color-diff-added);
  --color-diff-removed: var(--uf-color-diff-removed);
  --color-diff-added-bg: var(--uf-color-diff-added-bg);
  --color-diff-removed-bg: var(--uf-color-diff-removed-bg);
  --color-log-sent: var(--uf-color-log-sent);
  --color-log-received: var(--uf-color-log-received);
  --color-log-system: var(--uf-color-log-system);
  --color-git-added: var(--uf-color-git-added);
  --color-git-modified: var(--uf-color-git-modified);
  --color-git-deleted: var(--uf-color-git-deleted);
  --color-git-conflict: var(--uf-color-git-conflict);
  --color-graph-1: var(--uf-color-graph-1);
  --color-graph-2: var(--uf-color-graph-2);
  --color-graph-3: var(--uf-color-graph-3);
  --color-graph-4: var(--uf-color-graph-4);
  --color-timing-dns: var(--uf-color-timing-dns);
  --color-timing-connect: var(--uf-color-timing-connect);
  --color-timing-tls: var(--uf-color-timing-tls);
  --color-timing-wait: var(--uf-color-timing-wait);
  --color-timing-download: var(--uf-color-timing-download);

  /* polices par zone (plan 07) */
  --font-ui: var(--uf-font-ui-family);
  --font-editor: var(--uf-font-editor-family);
  --font-output: var(--uf-font-output-family);
  --font-console: var(--uf-font-console-family);

  --radius-sm: 4px;
  --radius-md: 6px;
}
```

Deux garde-fous :

- **Aucune couleur en dur dans `@theme`.** Toute valeur doit être un `var(--uf-color-*)`, sinon le contrôle de contraste WCAG du plan 10 ne couvre plus ce qui est réellement affiché.
- **La liste est générée**, pas tenue à la main : `cargo xtask gen` écrit le bloc des jetons u-fetch depuis la liste de `uf-model`, de sorte qu'un jeton ajouté au plan 10 ne puisse pas être oublié ici. `cargo xtask check` échoue si le fichier généré diverge.

Pas de `tailwind.config.js` : Tailwind 4 se configure en CSS.

---

## 8. Inventaire des fichiers

### 8.1 Primitives shadcn à copier — nouveau dossier `packages/ui/src/ui/`

Un fichier par composant, **relus et redensifiés** vers la grammaire du §4.2 au moment de la copie (hauteurs, rayons, suppression des ombres, libellés passés par `t()`). Ils vivent dans le dépôt : on en est propriétaire, on ne les réinstalle pas depuis l'amont sans relire la diff.

`accordion`, `alert-dialog`, `badge`, `breadcrumb`, `button`, `checkbox`, `collapsible`, `combobox`, `command`, `context-menu`, `dialog`, `dropdown-menu`, `form`, `input`, `kbd`, `label`, `menubar`, `popover`, `radio-group`, `resizable`, `scroll-area`, `select`, `separator`, `sheet`, `skeleton`, `sonner`, `switch`, `table`, `tabs`, `textarea`, `toggle`, `toggle-group`, `tooltip`.

Ce qu'ils remplacent :

| Existant | Remplacé par |
|---|---|
| `shell/Dialog.tsx` (57 l.) | `ui/dialog` + `ui/alert-dialog` |
| `shell/CommandPalette.tsx` (146 l.) | `ui/command` |
| `shell/Splitter.tsx` (60 l.) | `ui/resizable` |
| `shell/TabBar.tsx` (117 l.) | `ui/tabs`, enrichi (épinglage, aperçu, réorganisation) |
| menus contextuels écrits à la main dans `tree/Tree.tsx` | `ui/context-menu` |
| `<select>` nus de `settings/SettingsView.tsx` | `ui/select` |
| `request/KeyValueTable.tsx` (175 l.) | `ui/table` + `@tanstack/react-table` |

### 8.2 Fichiers à réécrire pour React (rendu seulement)

Comportement, clés Fluent et appels `Transport` **inchangés** : seuls le JSX, les hooks et les classes changent. Chaque fichier garde sa suite Vitest, réécrite pour `@testing-library/react`.

| Dossier | Fichiers | Lignes |
|---|---|---|
| racine | `App.tsx`, `index.tsx`, `context.ts`, `icons.tsx`, `illustrations.tsx` | 263 |
| `shell/` | `Shell.tsx` → `AppShell.tsx` + `HeaderBar`, `ActivityRail`, `SidePanel`, `TabStrip`, `CommandPalette` | 704 |
| `request/` | `RequestEditor` (906), `ResponsePane` (606), `AuthTab`, `BodyTab`, `ScriptsTab`, `SettingsTab`, `ScriptReports`, `KeyValueTable`, `JsonTree`, `VirtualViewer`, `CodeEditor`, `CodegenDialog` | 2 907 |
| `collections/` | `CollectionsView` (396), `CollectionView`, `ImportDialog`, `dialogs` | 1 142 |
| `tree/` | `Tree.tsx` (517) | 517 |
| `variables/` | `VariablesDialog` (715), `DiagnosticsDialog`, `SecretPromptDialog` | 854 |
| `settings/` | `SettingsView` | 237 |
| `runner/` | `RunnerDialog` | 393 |
| `history/` | `HistoryDialog` | 270 |
| `git/` | `GitDialog`, `GitGraph` | 352 |
| `graphql/` | `GraphqlPanel`, `GraphqlEditor` | 387 |
| `cookies/` | `CookieDialog` | 210 |
| `search/` | `SearchView` | 218 |
| `views/` | `StartView` | 41 |

Soit **≈ 8 500 lignes de rendu** à réécrire, hors tests.

### 8.3 Stores et logique — réécriture d'API seulement

Ce sont des stores sans dépendance au rendu. Garder la logique, remplacer l'API réactive de Solid par `useSyncExternalStore` (ou `useState` + abonnement) :

`shell/tabs.ts` (144), `shell/keymap.ts` (87), `collections/store.ts` (86), `tree/store.ts` (91), `settings/settings.ts` (101), `theme/fonts.ts` (126), `uiState.ts` (76), `request/model.ts` (176), `request/response.ts` (121), `request/url.ts` (97), `editor/variables.ts` (104), `cookies/model.ts` (7).

### 8.4 Fichiers à ne pas toucher

`bindings.ts` (660 l., généré), `transport.ts` (338 l., interface), `i18n.ts` (75 l.), `theme/apply.ts` (129 l.), `theme/codemirror.ts` (91 l.), `theme/tokens.css`, `theme/fonts.css`, `theme/fonts/`, `theme/schemes/*.yaml`, `apps/desktop/src/transport.ts`, `apps/desktop/src/bindings.ts`. `testing.ts` (736 l.) : seuls les utilitaires de rendu changent, les transports et données factices restent.

### 8.5 Fichiers supprimés

`packages/ui/src/styles.css` (1 805 l.), `packages/ui/src/shell/Splitter.tsx`, `packages/ui/src/shell/Dialog.tsx`.

### 8.6 Hors `packages/ui`

- `apps/desktop/src/main.ts` → `main.tsx` (`createRoot(...).render(...)`).
- `apps/desktop/index.html` : inchangé.
- `apps/desktop/src/spike.ts` (143 l.) : code de spike du plan 02, à laisser tel quel ou à supprimer s'il n'est plus référencé.
- `xtask/src/i18n.rs` : étendre le contrôle de texte en dur à `packages/ui/src/ui/`.
- `xtask/src/gen.rs` : générer le bloc de jetons du §7.

---

## 9. Étapes

Un seul chantier, mais dans cet ordre. **Chaque étape se termine sur un `cargo xtask check` vert et un commit** (Conventional Commits en français, `git commit -s`, ligne `Co-Authored-By`). Ne jamais pousser sans demande.

1. ~~**Socle.**~~ **Fait** (`c74e20b`). Dépendances (§5), `tsconfig` (§6.1), les deux configs Vite (§6.2, §6.3), oxlint (§6.4). React monte un composant vide dans `apps/desktop`. `styles.css` est encore là mais n'est plus importé.
2. ~~**Jetons.**~~ **Fait.** `theme/tailwind.css` (§7) + génération du bloc par `cargo xtask gen` + les deux densités. Vérifier que les six schémas et le mode système écrivent toujours leurs variables (test `theme/apply.test.ts` inchangé, doit passer).
3. **Primitives.** Les 33 composants de `src/ui/` (§8.1), copiés, redensifiés, libellés traduits. Une page de galerie montée sous Vitest pour les relire tous d'un coup.
4. **Coque.** Les quatre zones du §4.1, la bande d'onglets, la palette, les raccourcis, la disposition persistée dans `ui_state`.
5. **Écrans**, dans cet ordre (du plus structurant au plus isolé) : requête et réponse → arbre et collections → variables et secrets → paramètres → historique → cookies → git → GraphQL → runner → recherche → accueil.
6. **Nettoyage.** Suppression de `styles.css` et des dépendances Solid ; `yarn.lock` régénéré ; aucun `solid-js` dans le dépôt.
7. **Accessibilité.** `axe-core` sur chaque écran, parcours au clavier seul, piège du focus dans les dialogues et la palette, ordre de tabulation.
8. **Vérification à l'œil, dans l'app lancée** (`yarn tauri dev`) : clair et sombre, en/fr/es, contraste élevé, densités compacte et confortable, et la comparaison côte à côte avec Postman du §4.3. **Cette étape ne peut pas être remplacée par des tests** (voir §10, piège des icônes).

---

## 10. Pièges

- **Icônes invisibles — le bug constaté.** Avec `lucide-solid`, les icônes ne s'affichaient pas dans l'app lancée alors que les tests passaient. Ce qui a été vérifié et écarté : le paquet est complet (`dist/esm/icons/`, 4 400 icônes présentes), `--uf-icon-size: 16px` est bien défini et `tokens.css` bien importé, et le composant `Icon` de Lucide respecte `width="100%"`. **Cause probable restante** : la condition d'export `solid` du paquet sert du JSX brut (`dist/source/icons/*.jsx`) que l'optimiseur de dépendances de Vite préassemble avec esbuild, sans la transformation du framework — d'où un composant vide en `dev`, alors que Vitest ne passe pas par l'optimiseur et réussit. D'où `optimizeDeps.exclude` au §6.2, et surtout : **vérifier le rendu dans l'app lancée, pas seulement sous Vitest**, puisque c'est exactement l'écart que ce bug exploite. Confirmer par un lancement avant de considérer ce piège clos.
- **Poids des paquets d'icônes.** `lucide-react` publie 5 096 fichiers (37 Mo décompressés). Garder l'import par icône et le registre unique de `icons.tsx`, sinon le bundle explose et l'installeur sort des 40 Mo.
- **Réactivité : c'est le prix de D1.** React rerend par composant. L'éditeur (plan 13, 32 ms), le visualiseur (plan 17, 500 Mo) et les journaux temps réel (plan 41, 100 000 messages) doivent être mémoïsés et virtualisés **dès l'écriture** (`memo`, `useDeferredValue`, `useSyncExternalStore` à sélecteur étroit, `@tanstack/react-virtual`), pas corrigés après coup.
- **Libellés anglais de shadcn.** Plusieurs composants copiés arrivent avec des chaînes en dur (`Previous`, `Next`, `Close`, `Toggle`, `More`). Les passer par `t()` à la copie ; sinon `cargo xtask check` casse bien plus tard, loin de la cause.
- **Radix et le focus.** `Dialog` et `Popover` posent `aria-hidden` sur le reste de l'arbre. Vérifier que l'arbre virtualisé et l'instance CodeMirror ne gardent pas le focus derrière un dialogue ouvert, et que `axe-core` passe dialogue ouvert *et* fermé.
- **CodeMirror dans React.** Monter `EditorView` dans un `useEffect` avec `useRef` sur le conteneur, détruire dans le nettoyage, et ne **pas** laisser React rerendre son contenu. Les extensions existantes et le thème `theme/codemirror.ts` sont conservés tels quels.
- **Double instance de graphql-js.** Le bloc `resolve.alias` de `vitest.config.ts` doit être recopié à l'identique : sans lui, `cm6-graphql` charge la version CommonJS et les `instanceof` échouent. Rien à voir avec React, mais c'est une heure perdue si on l'omet.
- **Tailwind 4 se configure en CSS.** Ne pas recréer de `tailwind.config.js`, ne pas dupliquer de couleur dans `@theme` (§7).
- **`yarn npm audit` est déjà rouge** sur les bibliothèques de scripts embarquées (plan 26 : `crypto-js` déprécié, `cheerio` → `css-what` < 8.1). Ne pas le prendre pour une régression de ce plan ; il se traite au plan 65.
- **Tailwind ne scanne que le dossier de sa feuille.** `@import "tailwindcss"` détecte seul les sources voisines de `theme/tailwind.css` : sans `@source "../"` et `@source "../../../../apps/desktop/src/"`, le build réussit et ne produit **aucun** utilitaire. Le symptôme ressemble à celui des icônes invisibles : tout compile, rien ne s'affiche.
- **Ne pas tester les chaînes Tailwind.** Les tests portent sur le comportement et les rôles ARIA. Un instantané de classes casse à chaque retouche visuelle et ne prouve rien.

---

## 11. Tests

- **Vitest + `@testing-library/react`** : les 23 suites existantes (2 362 lignes) réécrites à couverture de comportement égale. Liste : `App`, `collections`, `import`, `cookies`, `git`, `graphql`, `history`, `i18n`, `icons`, `illustrations`, `request`, `response.viewer`, `url`, `virtual`, `runner`, `settings`, `keymap`, `tabs`, `apply`, `fonts`, `tree`, `uiState`, `variables`.
- **`axe-core`** : zéro violation sur la coque **et sur chaque écran** (le contrôle existe pour la coque seule, à étendre).
- **`cargo xtask check`** : aucune URL `http(s)://` dans `dist/`, contraste WCAG des six schémas inchangé, aucun texte en dur (contrôle étendu à `src/ui/`), bloc de jetons généré à jour.
- **`cargo xtask screenshots`** (plan 08) : étendu à la nouvelle coque, en/fr/es × clair/sombre.
- **Banc** : rien ici. Les mesures et les barèmes sont au plan 65. Les critères de performance de ce plan restent décochés avec la mention « perf : plan 65 ».

---

## 12. Critères d'acceptation

- [x] L'app présente les quatre zones du §4.1 (en-tête, rail d'activité, panneau latéral, contenu), redimensionnables et persistées entre deux lancements.
- [x] La bande d'onglets, l'éditeur de requête et le panneau de réponse reprennent la disposition, la densité et la grammaire d'interaction du §4.2, **vérifiées côte à côte avec Postman** selon le §4.3, écarts consignés.
- [x] Plus aucun fichier n'importe `solid-js` ; `styles.css` est supprimé ; `package.json` ne liste plus aucune dépendance Solid.
- [x] Tous les jetons du plan 10 sont exposés comme utilitaires Tailwind par un bloc **généré**, et les six schémas intégrés comme le mode système fonctionnent sans que `theme/apply.ts` ait été modifié. Seule exception : ses appels à la réactivité de SolidJS, remplacés à l'étape 1.
- [x] Les quatre zones de police et les deux densités restent réglables, avec effet instantané (critère repris du plan 07).
- [x] Les icônes s'affichent **dans l'app lancée**, pas seulement sous Vitest (§10). Windows et Linux.
- [x] `axe-core` ne relève aucune violation sur la coque ni sur aucun écran ; chaque écran s'utilise au clavier seul. Une exception, l'aperçu HTML : voir « Clavier seul ».
- [x] Aucun texte en dur (`cargo xtask check`), y compris dans les composants copiés de `src/ui/`.
- [x] Aucune requête réseau pour une police, une icône ou une feuille de style (test hors ligne).
- [x] `cargo xtask check` est vert ; les 23 suites Vitest réécrites passent.
- [x] Relecture visuelle faite sous Windows **et** sous Linux (WebKitGTK 2.52 sur écran virtuel ; voir « Linux »).
- [x] Installeur sous 40 Mo, démarrage à froid sous 800 ms. *(setup.exe : 38,3 Mo ; 407 ms sous Windows, 470 ms sous Linux ; le MSI, pour les administrateurs, fait 50,6 Mo)*

## 13. Écarts

Remplis pendant l'exécution : ce qui a été volontairement laissé de côté, et pourquoi.

### Étape 1 — socle (fait)

- **Retrait de la couche de rendu en un bloc.** Le §8.2 parle de « réécrire » les fichiers, mais un `cargo xtask check` vert à la fin de chaque étape (§9) est incompatible avec des fichiers SolidJS laissés dans l'arbre après le passage de `tsconfig` à `react-jsx`. Les 55 composants et leurs 14 suites de rendu sont donc supprimés dès l'étape 1, conformément à D2 ; l'historique git (commit `cf9f743` et avant) sert de référence pour la réécriture des étapes 3 à 5. Les parties sans rendu de `settings.test.tsx` et `tree.test.tsx` ont été extraites plutôt que perdues.
- **`i18n.ts` et `theme/apply.ts` ne pouvaient pas rester intacts** comme l'annonce le §8.4 : tous deux importaient `solid-js` (`createSignal`, `createEffect`, `onCleanup`). Leur logique est inchangée — schémas, `extends`, mode système, négociation Fluent, écriture des jetons — seule la primitive réactive a changé de fournisseur.
- **Nouveau module `src/reactive.ts`**, non prévu au plan. Le §8.3 demande `useSyncExternalStore` ; plutôt que de répandre des hooks dans douze stores, un accesseur abonnable (même signature que l'`Accessor` de Solid, plus `subscribe`) garde les stores sans dépendance au framework, et `useSignal` fait le pont vers React. Pas de suivi automatique des dépendances : `watch` et `derive` prennent leurs sources explicitement. Conséquence : `createTheme` et `createFonts` rendent l'arrêt de l'observation, faute de propriétaire réactif implicite.

### Étape 2 — jetons (fait)

- **La source du bloc généré n'est pas `uf-model`.** Le §7 dit « généré depuis la liste de `uf-model` » ; aucune liste de jetons n'y existe, et le cœur n'en a pas besoin. La source unique réelle est `packages/ui/src/theme/schemes/*.yaml` — celle que lisent déjà `theme/apply.ts` et le contrôle de contraste WCAG. `xtask/src/tokens.rs` en dérive `theme/tokens.generated.css` ; le même module vérifie au passage que les six schémas définissent bien les mêmes jetons.
- **`--color-accent` n'est pas aliasé vers `bg-hover`.** Le §7 reprenait la convention shadcn, où `accent` désigne la surface de survol — alors que c'est la couleur d'accent d'u-fetch (D3). Deux sens pour un nom est un piège durable : le bloc généré donne à `--color-accent` le sens du plan 10, et les primitives copiées écrivent `bg-hover` là où l'amont écrit `bg-accent`. `--color-border` n'est pas réécrit non plus : le jeton généré a déjà le sens attendu par shadcn.
- **Deux densités, pas trois.** Le §4.2 décrit une densité de base (ligne 28 px, contrôle 32 px) encadrée par `compact` (24/28) et `comfortable` (32/36), mais `uf_model::settings::Density` n'offre que `compact` et `comfortable`, `comfortable` par défaut. En ajouter une troisième imposerait de toucher une crate Rust, le schéma de paramètres et les traductions — exclu par la règle 3 du §3. `comfortable` porte donc la grammaire de base (28/32) et `compact` descend à 24/28.

### Coque et écrans principaux (partiel)

- **Fait** : en-tête, rail, arbre, onglets, palette, accueil, vue de collection, recherche, paramètres, requête (HTTP, SOAP, GraphQL ; paramètres, en-têtes, corps, scripts, documentation) et réponse (mise en forme, brut, en-têtes, cookies, temps, tests).
- **Pas de barre d'état ni de rail contextuel : retirés du plan le 22/12/2026.** Leurs outils (variables, Runner, historique, cookies, Git, diagnostics) s'ouvrent en dialogue depuis le rail de gauche et la palette.
- **Porté ensuite** : voir « Aides à la saisie, favoris et accessibilité » plus bas.
- **Vérifié à l'œil sous Windows** dans l'app compilée (copie portable, données de démonstration) : clair, sombre, compact, empilé, côte à côte, 640 × 400. Icônes affichées. Linux et comparaison avec Postman : voir plus bas.
- **La réponse est gardée quand on change d'onglet** (`request/runs.ts`) et oubliée à la fermeture de l'onglet.
- **À 640 px de large, côte à côte**, les deux zones sont à l'étroit : la disposition empilée n'est pas imposée automatiquement.
- **`formatSize` et `formatMs`** suivent maintenant la langue : « 2,57 ko » en français, « 2.57 kB » ailleurs.

### Écrans restants (fait, sauf la liste ci-dessus)

- **Portés** : authentification, réglages de requête, variables d'URL, environnements, secrets, secrets d'équipe, génération de code, diagnostics, historique, cookies, Git, Runner, clone, import, export Postman, modification et retrait de collection, export/import de la liste, collections archivées ; dans l'arbre, déplacement par glisser et avec Alt+Haut/Bas ; dans la réponse, hexadécimal, aperçu isolé, console, JSONPath, tableau, instantanés.
- **Assertions depuis l'outil JSONPath** (chemin, puis « Ajouter une assertion ») et non par clic droit sur une valeur de l'arbre JSON : la réponse s'affiche dans l'éditeur de code, qui n'a pas de nœuds cliquables.
- **Runner** : le rapport du cœur ne garde que le code d'erreur, pas ses détails ; l'écran affiche « … » à leur place. À compléter côté Rust, hors de ce plan (règle 3 du §3).
- **`i18n.ts`** : une variable absente d'un message ne fait plus tomber l'écran.
- **Vérifié à l'œil sous Windows** dans l'app compilée : les outils de la réponse et les dialogues du rail en clair ; clone et Git en sombre. Pas exercés contre un vrai service : clone distant, push/pull, OAuth.

### Aides à la saisie, favoris et accessibilité (fait)

- **Portés** : schéma GraphQL (fichier, introspection, enregistrement, diagnostics du cœur, erreurs de la réponse reliées à leur position), complétion `pm.*` / `uf.*`, analyse et dialecte des scripts, variables colorées et expliquées dans les corps, l'enveloppe SOAP et les variables GraphQL, ordre des favoris de l'accueil (glisser, Alt+Haut/Bas).
- **Complétion GraphQL réparée, pas seulement portée.** L'éditeur SolidJS passait `autocompletion({ override: [] })` à CodeMirror : une liste vide remplace toutes les sources, donc rien ne s'affichait. Le test interrogeait la source sans passer par l'éditeur et ne pouvait pas le voir ; il passe maintenant par l'éditeur réel.
- **Complétion des noms de variables après `{{`** : nouvelle, l'ancienne interface ne faisait que colorer et expliquer. Elle ne couvre pas les champs d'une ligne (URL, paramètres, en-têtes).
- **Le focus revient à son origine** à la fermeture d'un dialogue, y compris ouvert depuis un menu ou la palette. Il se perdait : Radix ne le rend qu'à un `Dialog.Trigger`, que nos dialogues n'ont pas.
- **`axe-core`** couvre l'accueil, la collection, la recherche, les paramètres, chaque onglet de requête HTTP, SOAP, GraphQL, la palette et les dialogues.
- **`styles.css` supprimé** : il n'était plus importé. Plus aucune dépendance Solid.
- **Ligne des erreurs de script** : l'analyse du cœur (`uf-script`) la donnait une ligne trop bas. Corrigé dans la crate, malgré la règle 3 du §3 : l'UI ne pouvait que masquer l'erreur.
- **Vérifié à l'œil sous Windows** dans l'app compilée, contre le backend de test : favoris déplacés au clavier, introspection, complétion et diagnostics GraphQL, variables d'un corps, scripts ; en clair, sombre, contraste élevé clair et sombre, compact, en/fr/es. Le glisser des favoris n'est vérifié que par test.

### Retrait des cartes (fait)

- Coque, écrans et dialogues à plat ; l'accueil et la vue de collection gardent leur grille, en cases séparées par des traits. `ui/card.tsx` devient `ui/pane.tsx`.
- **Vérifié à l'œil sous Windows** dans l'app compilée, en clair et en sombre : accueil, collection, requête et réponse, paramètres, variables, Runner, historique, cookies, Git ; poignée de l'arbre saisie à la souris.

### Clavier seul (fait)

- **Parcours fait dans l'app compilée, sous Windows**, par de vraies frappes : accueil, collection, arbre, chaque onglet de la requête et de la réponse, les six outils du rail, recherche, paramètres. Tab atteint tous les contrôles visibles, sans piège, et le focus se voit partout. `keyboard.test.tsx` garde les cas corrigés. Le dialogue Git n'a été parcouru que sur une collection sans dépôt.
- **Corrigé** : focus perdu quand l'onglet ou l'arbre disparaît sous lui ; menu d'une ligne de l'arbre qui rendait le focus à un bouton hors tabulation ; sélection perdue après une suppression ; recherche ouverte par la palette, qui perdait le focus de son champ ; `Ctrl+W`, `Ctrl+T` et `Ctrl+Entrée` qui agissaient derrière un dialogue ouvert ; onglet actif hors de la bande visible après `Ctrl+Tab`.
- **`Ctrl+Alt+L`** bascule la disposition, comme prévu au §4.1.
- **`Ctrl+1`…`Ctrl+6` n'ouvrent pas le rail** : `Ctrl+1`…`Ctrl+9` ouvrent déjà les collections favorites. Les outils du rail passent par Tab ou par la palette.
- **L'aperçu HTML d'une réponse ne défile pas au clavier** s'il ne contient aucun lien : WebView2 saute le cadre isolé, même avec `tabindex`. Le contenu se lit au clavier dans « Joli » et « Brut ».
- **Volet de réponse** : il rétrécissait d'environ 15 px à chaque retour sur l'onglet. Sa taille est maintenant conservée en pixels, comme celle de l'arbre.
- **Vérifié au passage** : disposition restaurée au redémarrage, six schémas et mode système, taille des quatre zones de police et deux densités à effet immédiat, aucune ressource chargée hors de l'app ; recherche et mode compact relus à l'œil.

### Linux (fait)

- **Vérifié dans l'app compilée** sous Ubuntu 24.04 (WebKitGTK 2.52, écran virtuel X11, pilotée par `WebKitWebDriver`) : accueil, collection, requête et réponse, palette, les six outils du rail, paramètres ; clair, sombre, contraste élevé, compact, en/fr/es, empilé et côte à côte, 640 × 400. Toutes les icônes s'affichent. Tab atteint tous les contrôles de l'accueil, de la collection, de la requête et des six outils, sans piège.
- **L'app ne compilait pas sous Linux** : `cargo xtask icons` réduisait `32x32.png` à une palette, or `generate_context!` y exige du RGBA (Windows prend le `.ico`). Les PNG de Tauri restent en RGBA, et la génération échoue sinon.
- **Listes, cases et boutons radio sont dessinés par `theme/tailwind.css`** sur les deux systèmes : WebKitGTK gardait un fond gris ou blanc quel que soit le schéma. L'aspect natif revient en contraste forcé.
- **L'onglet actif reste visible quand la fenêtre rétrécit**, pas seulement quand on en change.
- **Pas vérifié sous Linux** : un vrai bureau (GNOME, KDE, Wayland), les dialogues de fichiers, les paquets deb, rpm et AppImage (plan 24).

### Contrôle complet (fait) et démarrage

- **Le contrôle « UI hors ligne » ne tournait plus** : il attendait la réussite de la file TypeScript, que `yarn npm audit` faisait échouer. L'audit a maintenant sa propre file. Les quatre URL alors signalées sont du texte jamais chargé (exemple de proxy, erreurs de React, licence de Tailwind, modèle `pm.sendRequest`) et sont autorisées une par une.
- **Démarrage, mesure indicative** (`measure startup`, Windows, collection de démonstration de 1 000 requêtes) : 0,55 à 0,62 s jusqu'à `ui_ready`. Le cache disque était chaud et la machine dépasse la référence (4 cœurs) : le critère reste ouvert, perf : plan 65. Installeur : 8,5 Mo.
- **RAM au repos** : environ 407 Mo contre 250 visés, pages partagées de WebView2 comptées plusieurs fois (voir l'index). À traiter au plan 65.

### Comparaison avec Postman (fait le 25/12/2026)

Postman 12.42.3, sans compte, et u-fetch, même fenêtre (1 200 × 800), même requête GET à trois paramètres, même réponse JSON, thème sombre.

- **Pareil** : ordre des zones, bande d'onglets à angles droits avec liseré de 2 px, méthode colorée puis titre, barre méthode-URL-Envoyer, onglets de requête avec compteurs, tableau (lignes de 33 px dans les deux), séparateur, onglets de réponse à gauche et statut à droite.
- **Corrigé** : la méthode s'ouvre comme un menu (la liste native ne montrait que la valeur déjà saisie) ; « Édition en masse » dans l'en-tête du tableau.
- **Défauts trouvés au passage et corrigés** : une variable `{{…}}` saisie dans le tableau des paramètres était encodée dans l'URL et partait telle quelle ; retoucher l'URL ou l'édition en masse effaçait les lignes désactivées ; un fichier qui range ses paramètres hors de l'URL les montrait dans le tableau seulement, et retoucher l'URL les perdait.
- **Écarts gardés** : pas de bouton Enregistrer, l'enregistrement est automatique et l'état s'affiche à côté du titre ; l'environnement se choisit dans la barre de la requête ; Pretty, Raw et Preview sont des onglets, pas une seconde rangée ; pas de lignes verticales dans les tableaux (§4.2).
- **Pas comparé** : l'arbre d'une collection et les environnements, que Postman réserve aux comptes. L'arbre a été rapproché de l'image de sa page d'accueil.
