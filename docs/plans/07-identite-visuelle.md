# 07 : Identité visuelle et coque de l'interface

**Phase** P1 · **Statut** à faire · **Dépend de** 01, 06 · **Suite** 08, 09, 10

## But
Jetons de design en variables CSS, registre d'icônes Lucide, une police par zone, et la coque commune (disposition, onglets, palette `Ctrl+K`, raccourcis). Tous les écrans suivants s'appuient dessus.

## À construire

### UI (`packages/ui/src/`)
- `theme/tokens.css` : variables CSS `--uf-color-*`, `--uf-space-*`, `--uf-radius-*`, `--uf-font-<zone>-{family,size,line}`, `--uf-icon-size`. Aucun CSS-in-JS. Densités via `[data-density="compact"|"comfortable"]` sur `<html>` (icônes 16 / 20 px).
- `theme/codemirror.ts` : thème CodeMirror 6 dérivé des mêmes variables (utilisé dès le plan 13).
- `icons.ts` : registre `export const icons = { "action.send": Send, "protocol.websocket": …, "git.branch": GitBranch, "status.error": CircleAlert, "env.protected": ShieldCheck, … } satisfies Record<string, Component>` + composant `<Icon name="…" label?>` (`aria-hidden` sans `label`, sinon `aria-label` traduit + infobulle). Dépendance `lucide-solid`, import par icône.
- Lint : `no-restricted-imports` dans `.oxlintrc.json` interdit `lucide-solid` hors de `packages/ui/src/icons.ts` et `icons/custom/` (override par fichier).
- `fonts/` : WOFF2 variables, latin + latin étendu, embarqués (`@font-face` locaux) : Inter, IBM Plex Sans, Geist, Noto Sans ; JetBrains Mono, IBM Plex Mono, Cascadia Code, Fira Code, Geist Mono, Source Code Pro. Licences OFL dans `licenses/`. Les 4 polices par défaut sont préchargées ; les autres chargées à la première sélection. ≈ 3 Mo en tout.
- `shell/` : `Shell.tsx` (barre latérale, zone d'onglets, vue scindée requête/réponse horizontale ou verticale, barre d'état), `Tabs.tsx` (épinglé, aperçu temporaire, fermer les autres, rouvrir le dernier fermé), `CommandPalette.tsx` (`Ctrl+K`), `keymap.ts` (table action → raccourci, remappable au plan 09).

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
- `uf-core::search::fuzzy(query, items) -> Vec<Match>` avec `nucleo-matcher` pour la palette (actions, requêtes, collections). Commande `palette_search(query)`.
- État des onglets et tailles de panneaux : table `ui_state` de la base globale (`uf-db`, plan 11). D'ici là, `localStorage` derrière une fonction `persistUiState()` facile à remplacer.

### Fenêtres
Plusieurs fenêtres : `WebviewWindowBuilder` côté Rust, commande `open_window`. Capabilities par fenêtre minimales.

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
- [ ] Les quatre zones ont leur police par défaut et se règlent séparément, avec effet instantané.
- [ ] Aucune requête réseau pour charger une police ou une icône (test hors ligne).
- [ ] Aucun écran n'importe Lucide directement (lint).
- [ ] Onglets, palette et raccourcis fonctionnent au clavier seul ; contrôle `axe-core` sans erreur.

## Pièges
- Le contrôle de texte en dur (`xtask/src/i18n.rs`) s'applique à tous les nouveaux composants : textes via `t()`.
- Les polices pèsent dans l'installeur (budget 25 Mo, plan 24) : sous-ensembles latin uniquement.
- La RSS au démarrage est déjà au-dessus du budget (plan 05) : ne pas charger les polices non utilisées.
