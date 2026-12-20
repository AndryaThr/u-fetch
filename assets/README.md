# Images d'u-fetch

Une source SVG par visuel. Toutes les déclinaisons (ICO, PNG, BMP, favicon, PWA) sont produites par `cargo xtask icons` dans `assets/generated/` (ignoré par git), sauf le jeu de Tauri, écrit dans `apps/desktop/src-tauri/icons/` et commité.

## Dossiers

| Dossier          | Contenu                                                                                                                                                                           |
| ---------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `brand/`         | `icon.svg` (> 32 px), `icon-small.svg` (16–32 px, traits épaissis), `icon-mono.svg` (`currentColor`), `icon-mono-white.svg` (installeurs), `logo.svg` (icône + nom, pour le site) |
| `protocols/`     | Icônes des protocoles sans équivalent Lucide, chargées par `packages/ui/src/icons.tsx`                                                                                            |
| `illustrations/` | États vides, chargés à la demande par `packages/ui/src/illustrations.tsx`                                                                                                         |
| `installer/`     | Images NSIS (150 × 57, 164 × 314) et WiX (493 × 58, 493 × 312)                                                                                                                    |

## Règles

- **Icône** : carré arrondi bleu (`#3b6fe0` → `#2447a8`), un « u » blanc dont la branche droite remonte en flèche : la requête part et la réponse revient. Grille 512, trait 48.
- **Protocoles et illustrations** : style Lucide. Grille 24 px (illustrations : 96 px), trait 2 px, extrémités et angles arrondis, `stroke="currentColor"`. Surfaces : `var(--uf-color-bg-subtle)`, élément mis en avant : `var(--uf-color-accent)`. Ainsi elles suivent le schéma de couleurs, contraste élevé compris.
- Pictogrammes évocateurs, jamais les logos officiels des protocoles.
- SVG écrits à la main, minimaux : pas de métadonnées d'éditeur, pas de `style` embarqué.
- Images embarquées dans l'app : moins de 1 Mo au total.
- Nom : « u-fetch », toujours en minuscules, avec le trait d'union.
