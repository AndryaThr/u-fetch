# 10 : Schémas de couleurs

**Phase** P1 (lot 1) + P2 (lot 2) · **Statut** fait · **Dépend de** 07, 09 · **Utilisé par** 77

> Le [plan 77](77-refonte-interface.md) ne modifie rien ici : `theme/apply.ts`, les schémas YAML, la résolution d'`extends`, le mode système et le contrôle de contraste WCAG restent la source unique des couleurs. Tailwind se contente de consommer les `--uf-color-*` par un bloc `@theme inline` **généré** depuis la liste de jetons (§7 du plan 77). Un jeton ajouté ici apparaît donc automatiquement comme utilitaire Tailwind.

## But
Mode (`system`/`light`/`dark`) et schéma (un pour le clair, un pour le sombre) séparés. Un schéma donne les valeurs des jetons du plan 07. Changement instantané. Réglage utilisateur seulement.

## Conception
- Paramètres (plan 09) : `theme`, `colorScheme.light`, `colorScheme.dark`, `accentColor` (remplace l'accent du schéma).
- Jetons couverts : surfaces, textes, bordures, accent ; syntaxe (JSON, XML, GraphQL, JS, YAML) ; méthodes HTTP (`method.get`…) ; statuts (`status.2xx`…`status.5xx`) ; diff ; journal temps réel (envoyé, reçu, système) ; badges git, branches du graphe ; cascade des timings.
- La couleur d'un environnement reste indépendante du schéma.
- Mode `system` : `matchMedia("(prefers-color-scheme: dark)")` + écoute du changement.

## Format d'un schéma
```yaml
# <config>/themes/mon-theme.yaml
$schema: ../schemas/theme.schema.json
name: Mon thème
extends: u-fetch-dark       # facultatif
colors:
  accent: "#7c5cff"
  method.get: "#3fb950"
  status.4xx: "#d29922"
syntax:
  string: "#a5d6ff"
```

## À construire

### Lot 1 (P1)
- Schémas intégrés en YAML dans `packages/ui/src/theme/schemes/` (même format que les schémas personnalisés) : `u-fetch-light`, `u-fetch-dark`, `github-light`, `github-dark`, `high-contrast-light`, `high-contrast-dark` (AAA).
- `packages/ui/src/theme/apply.ts` : lit le sous-ensemble YAML des schémas, résout `extends`, écrit `--uf-color-<jeton>` (`.` → `-`) et `--uf-syntax-<jeton>` sur `<html>`, sans rechargement ; `data-mode` et `color-scheme` suivent le mode. Les couleurs ne vivent plus dans `tokens.css`. Le thème CodeMirror (plan 13) lira les mêmes variables.
- Écran des paramètres : `general.colorScheme.*` proposés en liste des schémas intégrés.
- Contrôle de contraste dans `cargo xtask check` (`xtask/src/contrast.rs`, étape « contraste des schémas ») : calcule le ratio WCAG des paires définies (texte/surface, méthode/surface, statut/surface…) pour chaque schéma intégré : AA (4,5:1 texte normal) partout, AAA (7:1) pour contraste élevé.

### Lot 2 (P2)
- Schémas : One Light/Dark, Solarized clair/sombre, Gruvbox clair/sombre, Catppuccin Latte/Mocha, Nord, Dracula, Tokyo Night, Monokai (sombres), variantes daltonisme d'u-fetch (formes et libellés en plus de la couleur).
- Schémas personnalisés : `<config>/themes/*.yaml`, `record!` `Theme` dans `uf-model` → `schemas/theme.schema.json` ; lecture et watcher `notify` dans `uf-core` ; commandes `themes_list`, `theme_get(name)`, événement `themes_changed`.
- Éditeur visuel avec aperçu en direct ; écran qui signale les paires de contraste insuffisantes.
- Import VS Code (`uf-core::theme::from_vscode(json) -> Theme`) : table de correspondance `colors` VS Code → jetons, `tokenColors` (scopes TextMate) → `syntax.*`. Export : écrire le YAML.

## Tests
- Résolution d'`extends` (chaîne, cycle → erreur `theme-extends-cycle`).
- Contraste : chaque schéma intégré passe le seuil.
- Import d'un thème VS Code populaire (fichier de test dans `crates/uf-core/tests/fixtures/`) : jetons principaux remplis.

## Critères d'acceptation

### Lot 1 (P1)
- [x] Lot 1 : les trois schémas et le mode système fonctionnent, avec changement instantané (Vitest ; à revoir dans l'app lancée).
- [x] Tous les schémas intégrés respectent WCAG AA (contrôle automatisé dans `cargo xtask check`) ; les variantes contraste élevé respectent AAA.

### Lot 2 (P2)
- [x] Lot 2 : schéma personnalisé avec `extends` rechargé à chaud ; un thème VS Code populaire s'importe correctement.

## Bilan du lot 2

- Schémas intégrés : `one-light`/`one-dark`, `solarized-light`/`solarized-dark`,
  `gruvbox-light`/`gruvbox-dark`, `catppuccin-latte`/`catppuccin-mocha`, `nord`,
  `dracula`, `tokyo-night`, `monokai` et les variantes daltonisme
  `u-fetch-light-cb`/`u-fetch-dark-cb` (champs `shapes` et `labels`).
- Modèle : `uf_model::theme::Theme` (`colors`, `syntax`, `shapes`, `labels`,
  `extends`, `name`, `$schema`) et `schemas/theme.schema.json` généré.
- Cœur : `uf_core::theme` (`ThemeSet`, `parse`, `to_yaml`, `from_vscode`, `watch`) ;
  schémas utilisateur dans `<config>/themes/*.yaml`, surveillance `notify` avec
  debounce. Erreurs : `theme-extends-cycle`, `theme-not-found`,
  `theme-invalid-id`, `theme-builtin-readonly`, `theme-vscode-invalid`, `themes-watch-failed`.
- IPC : `themes_list`, `theme_get(name)`, `theme_save(name, theme)`,
  `theme_delete(name)`, `theme_export(name)`, `theme_import_vscode(json)`,
  `theme_schema()`, `themes_watch(on_change)` (Channel `Vec<ThemeInfo>`, événement
  `themes_changed` côté UI par `onThemesChanged`).
- UI : `theme/themes.ts` (liste + schémas utilisateur résolus, relus à chaque
  `themes_changed`), `theme/contrast.ts` (mêmes paires WCAG que
  `xtask/src/contrast.rs`), éditeur visuel `theme/ThemeEditor.tsx` monté dans les
  paramètres : aperçu en direct, paires de contraste insuffisantes, duplication,
  enregistrement, suppression, import VS Code et export YAML. Les variantes
  daltonisme affichent leur forme devant le badge de méthode et le statut de
  réponse, et dans l'aperçu de l'éditeur.
- `<config>/themes/<id>.yaml` est écrit en forme canonique par `theme_save` ; un
  schéma utilisateur de même identifiant qu'un schéma intégré le masque (mais
  `theme_save` refuse d'écraser un identifiant intégré).

## Écarts (lot 2)
- L'éditeur visuel enregistre le schéma **résolu** : un fichier utilisateur qui
  portait `extends` est aplati quand on l'enregistre depuis l'éditeur. Le YAML à
  la main reste la voie pour les chaînes d'héritage.
- Les schémas intégrés ne se modifient pas : « Dupliquer » crée un schéma
  utilisateur (`<id>-copie`) à enregistrer.
- Le contrôle de contraste de l'éditeur est porté en TypeScript
  (`theme/contrast.ts`) pour l'aperçu en direct : il duplique la liste de paires
  de `xtask/src/contrast.rs` (même seuils AA / AAA). Un test Vitest vérifie que
  les 20 schémas intégrés passent ; les deux listes sont à tenir ensembles.
- Les repères daltonisme couvrent `method.*` et `status.*` ; les autres jetons
  colorés (diff, git, journal, graphe, timings, syntaxe) restent sans forme
  dédiée.
- `from_vscode` lit le JSONC (commentaires, virgules finales) et complète les
  jetons non fournis par `u-fetch-dark` (ou `u-fetch-light` si `type: light`).
