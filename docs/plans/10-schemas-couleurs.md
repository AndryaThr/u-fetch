# 10 : Schémas de couleurs

**Phase** P1 (lot 1) + P2 (lot 2) · **Statut** lot 1 fait · **Dépend de** 07, 09 · **Utilisé par** 77

> Le [plan 77](77-refonte-interface.md) ne modifie rien ici : `theme/apply.ts`, les six schémas YAML, la résolution d'`extends`, le mode système et le contrôle de contraste WCAG restent la source unique des couleurs. Tailwind se contente de consommer les `--uf-color-*` par un bloc `@theme inline` **généré** depuis la liste de jetons (§7 du plan 77). Un jeton ajouté ici apparaît donc automatiquement comme utilitaire Tailwind.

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
- [ ] Lot 2 : schéma personnalisé avec `extends` rechargé à chaud ; un thème VS Code populaire s'importe correctement.
