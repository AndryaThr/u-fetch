# 07 : Identité visuelle et coque de l'interface

**Phase** P1 · **Statut** rouvert par le [plan 77](77-refonte-interface.md) · **Dépend de** 01, 06 · **Suite** 08, 09, 10, 77

> **Ce qui reste valable** : les jetons d'espacement et de rayon, les quatre zones de police et leurs fichiers WOFF2, les densités, `uf-core::fonts::system_fonts`, `uf-core::search::fuzzy`, la table `ui_state`, l'ouverture de plusieurs fenêtres. **Ce qui est refait par le plan 77** : la coque (`shell/`), `styles.css`, le registre d'icônes (`lucide-solid` → `lucide-react`) et le framework d'UI lui-même (SolidJS → React 19 + shadcn/ui + Tailwind 4). La cible visuelle n'est plus décrite ici mais au §4 du plan 77.

## But
Jetons de design en variables CSS, registre d'icônes Lucide, une police par zone, et la coque commune (disposition, onglets, palette `Ctrl+K`, raccourcis). Tous les écrans suivants s'appuient dessus.

## À construire

### UI (`packages/ui/src/`)
- `theme/tokens.css` : variables CSS `--uf-color-*`, `--uf-space-*`, `--uf-radius-*`, `--uf-font-<zone>-{family,size,line}`, `--uf-icon-size`. Aucun CSS-in-JS. Densités via `[data-density="compact"|"comfortable"]` sur `<html>` (icônes 16 / 20 px).
- `icons.tsx` : registre `export const icons = { "action.send": Send, "protocol.websocket": …, "git.branch": GitBranch, "status.error": CircleAlert, "env.protected": ShieldCheck, … } satisfies Record<string, Component>` + composant `<Icon name="…" label?>` (`aria-hidden` sans `label`, sinon `aria-label` traduit + infobulle). Dépendance `lucide-solid`, import par icône.
- Lint : `no-restricted-imports` dans `.oxlintrc.json` interdit `lucide-solid` hors de `packages/ui/src/icons.tsx` (override par fichier).
- `theme/fonts/` : WOFF2 variables (IBM Plex Mono : 400 et 600 statiques), latin + latin étendu, repris de Fontsource, déclarés dans `theme/fonts.css` : Inter, IBM Plex Sans, Geist, Noto Sans ; JetBrains Mono, IBM Plex Mono, Cascadia Code, Fira Code, Geist Mono, Source Code Pro. Licences OFL dans `theme/fonts/licenses/`. Le navigateur ne télécharge un fichier `@font-face` qu'à la première utilisation : seules les polices affichées sont chargées. ≈ 0,9 Mo en tout.
- `theme/fonts.ts` : store des polices par zone (`createFonts`), réécrit les variables `--uf-font-<zone>-*` ; `zoneOf(element)` lit `data-zone`.
- `shell/` : `Shell.tsx` (barre latérale redimensionnable, zone d'onglets, barre d'état), `Splitter.tsx` (séparateur ARIA, servira à la vue scindée requête/réponse du plan 13), `tabs.ts` (store : épinglé, aperçu temporaire, fermer les autres, rouvrir le dernier fermé) et `TabBar.tsx`, `CommandPalette.tsx` (`Ctrl+K`), `keymap.ts` (table action → raccourci, remappable au plan 09).
- `views/` : `StartView.tsx` (accueil, raccourcis), `AppearanceView.tsx` (polices par zone, densité, langue ; devient une section des paramètres au plan 09).
- `context.ts` (`useApp()` : i18n, transport, polices), `uiState.ts` (`loadUiState` / `persistUiState`), `testing.ts` (transport factice, `axeViolations`).

### Polices par zone

| Zone | Clé | Couvre | Défaut | Taille / interligne |
|---|---|---|---|---|
| Interface | `fonts.ui` | menus, arbre, onglets, formulaires | Inter | 13 / 1,4 |
| Éditeurs | `fonts.editor` | URL, headers, body, scripts, YAML | JetBrains Mono (ligatures) | 13 / 1,5 |
| Sortie | `fonts.output` | body de réponse, visualiseur, tableau, diff | IBM Plex Mono | 13 / 1,5 |
| Console | `fonts.console` | console, journal temps réel, runner, vue brute | Cascadia Code | 12 / 1,4 |

Réglables par zone : famille, taille, interligne, ligatures, graisse. `Ctrl`+molette ou `Ctrl` `+`/`-` zoome la zone qui a le focus. Valeurs persistées au plan 09 ; ici, un store en mémoire suffit.

### Cœur
- `uf-core::fonts::system_fonts() -> Vec<String>` (crate `fontdb`, familles uniques triées). Commande Tauri `system_fonts`. Police introuvable : repli sur le défaut de la zone + avertissement.
- `uf-core::search::fuzzy(query, items) -> Vec<Match>` avec `nucleo-matcher` pour la palette (actions, requêtes, collections). Commande `palette_search(query, items)` : l'UI envoie les libellés traduits ; les requêtes et collections s'ajouteront côté cœur.
- État des onglets et tailles de panneaux : table `ui_state` de la base globale (`uf-db`, plan 11). D'ici là, `localStorage` derrière une fonction `persistUiState()` facile à remplacer.

### Fenêtres
Plusieurs fenêtres : `WebviewWindowBuilder` côté Rust, commande `open_window` (étiquettes `w-<n>`, couvertes par la capability `default`, sans permission de plugin).

## Étapes
1. Jetons + polices + densité ; remplacer `styles.css` actuel.
2. Registre d'icônes + règle de lint.
3. Coque, onglets, raccourcis, palette (avec `palette_search`).
4. Accessibilité : rôles ARIA (`tablist`, `tab`, `dialog`, `listbox`), ordre de focus, piège du focus dans la palette.
5. Test hors ligne : vérifier qu'aucune URL `http(s)://` n'apparaît dans `dist/` du build UI (script dans `cargo xtask check`) ; la CSP l'impose aussi.

## Tests
- Vitest : registre (chaque nom pointe vers un composant), `Icon` (aria), palette au clavier, onglets (ouvrir, épingler, fermer, rouvrir).
- `axe-core` dans Vitest (`vitest-axe` ou `axe-core` sur le DOM rendu) : zéro violation sur la coque.
- Rust : `system_fonts` non vide sous Windows ; `fuzzy` classe un préfixe exact en tête.

## Critères d'acceptation
- [x] Les quatre zones ont leur police par défaut et se règlent séparément, avec effet instantané (Vitest ; rendu à l'œil dans l'app à faire).
- [x] Aucune requête réseau pour charger une police ou une icône (test hors ligne).
- [x] Aucun écran n'importe Lucide directement (lint).
- [x] Onglets, palette et raccourcis fonctionnent au clavier seul ; contrôle `axe-core` sans erreur. (Coque du plan 77 : `keyboard.test.tsx`, et `apps/web/e2e/accessibility.test.mjs`, qui ouvre chaque élément, onglet et outil dans un vrai navigateur, en clair et en sombre, contrastes compris.)

## Pièges
- Le contrôle de texte en dur (`xtask/src/i18n.rs`) s'applique à tous les nouveaux composants : textes via `t()`.
- Les polices pèsent dans l'installeur (budget 40 Mo, plan 24) : sous-ensembles latin uniquement.
- La RSS au démarrage est déjà au-dessus du budget (plan 05) : ne pas charger les polices non utilisées.
