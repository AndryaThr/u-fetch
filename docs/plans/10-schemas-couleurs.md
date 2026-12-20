# 10 : Schémas de couleurs

> Mode clair, sombre ou système, et des schémas de couleurs qui couvrent toute l'interface d'un coup. Schémas personnalisés en YAML et import de thèmes VS Code.

**Phase :** P1 (lot 1) + P2 (lot 2) · **Dépend de :** [07](07-identite-visuelle.md), [09](09-parametres.md)

## Conception
- Le **mode** (`theme` : `system`, `light`, `dark`) et le **schéma** sont deux réglages distincts : un schéma pour le mode clair (`colorScheme.light`), un pour le mode sombre (`colorScheme.dark`). Avec `system`, l'app suit l'OS.
- Un schéma fournit les valeurs des jetons de design ([07](07-identite-visuelle.md#1-jetons-de-design)) pour :
  - surfaces, textes, bordures, accent (`accentColor` peut le remplacer) ;
  - coloration syntaxique (JSON, XML, GraphQL, JS, YAML) ;
  - **méthodes HTTP** et **codes de statut** (2xx à 5xx) ;
  - diff, journal temps réel (envoyé, reçu, système), badges git, branches du graphe git, cascade des timings.
- La couleur propre à chaque environnement reste indépendante du schéma.
- Changement instantané, sans rechargement. L'apparence est personnelle : réglable au niveau utilisateur uniquement, jamais dans une collection.

## Lot 1 (P1)
- Mode clair / sombre / système.
- Schémas **u-fetch** (clair, sombre), **GitHub** (clair, sombre), **Contraste élevé** (clair, sombre, WCAG AAA).

## Lot 2 (P2)
| Schémas | Variantes |
|---|---|
| One | One Light, One Dark |
| Solarized, Gruvbox | clair, sombre |
| Catppuccin | Latte, Mocha |
| Nord, Dracula, Tokyo Night, Monokai | sombre |
| Daltonisme | variantes de u-fetch qui ne reposent pas sur l'opposition rouge/vert (formes et libellés en plus de la couleur) |

**Schémas personnalisés :**
- Fichiers YAML dans `<config>/themes/*.yaml`, validés par `theme.schema.json` (généré, installé dans `schemas/`, publié sur le site).
- **Héritage** (`extends: u-fetch-dark`) pour ne redéfinir que quelques jetons.
- Rechargement à chaud ; **aperçu en direct** dans les paramètres, avec un éditeur visuel.
- **Import d'un thème VS Code** (JSON) : couleurs d'interface et `tokenColors` convertis.
- Export et partage sous forme de fichier.

```yaml
# ~/.config/u-fetch/themes/mon-theme.yaml
$schema: ../schemas/theme.schema.json
name: Mon thème
extends: u-fetch-dark
colors:
  accent: "#7c5cff"
  method.get: "#3fb950"
  status.4xx: "#d29922"
syntax:
  string: "#a5d6ff"
```

## Accessibilité
L'écran vérifie les **contrastes** (WCAG AA minimum pour le texte) de chaque schéma et signale les paires insuffisantes.

## Critères d'acceptation
- [ ] Lot 1 : les trois schémas et le mode système fonctionnent, avec changement instantané.
- [ ] Tous les schémas intégrés respectent WCAG AA (contrôle automatisé dans `cargo xtask check`) ; les variantes contraste élevé respectent AAA.
- [ ] Lot 2 : schéma personnalisé avec `extends` rechargé à chaud ; un thème VS Code populaire s'importe correctement.
