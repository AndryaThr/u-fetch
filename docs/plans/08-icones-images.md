# 08 : Icônes et images de l'application

**Phase** P1 · **Statut** fait (reste à voir l'icône dans une session GNOME et KDE) · **Dépend de** 07 · **Utilisé par** 24, 25, 66, 77

> Le registre `packages/ui/src/icons.tsx` passe de `lucide-solid` à `lucide-react` au [plan 77](77-refonte-interface.md) : même API `<Icon name="…" label?>`, mêmes noms de jetons, même règle de lint. Les sources SVG, `cargo xtask icons` et toutes les sorties générées sont inchangées. Voir aussi le §10 du plan 77 : les icônes ne s'affichaient pas dans l'app lancée alors que Vitest passait.

## But
Une source SVG par visuel ; toutes les déclinaisons (ICO, PNG, BMP, favicon, PWA) générées par `cargo xtask icons` ; rien de téléchargé à l'exécution.

## À construire

### Arborescence
```
assets/
├── README.md            grille, couleurs, règles, usage du nom et du logo
├── brand/               logo.svg, icon.svg, icon-small.svg (16–32 px, simplifiée), icon-mono.svg, icon-mono-white.svg
├── protocols/           graphql, grpc, socketio, mqtt, soap, sse, mcp (websocket, llm, http : Lucide)
├── illustrations/       états vides : aucune collection, collection vide, aucun historique, aucune réponse,
│                        recherche vide, hors ligne, erreur de chargement, collection introuvable, accueil
├── installer/           sources des images NSIS et WiX
└── generated/           sorties (ignoré par git, sauf ce que Tauri exige dans src-tauri/icons/)
```
SVG écrits à la main, minimaux, commités (pas de `svgo` : rien à nettoyer). Style Lucide pour protocoles et illustrations : grille 24 px, trait 2 px, extrémités et angles arrondis, `currentColor` et variables CSS (suivent le schéma de couleurs et le contraste élevé). Pictogrammes évocateurs, pas les logos officiels.

### `cargo xtask icons` (`xtask/src/icons.rs`)
Rendu `resvg` + `tiny-skia`, encodage `png`, `ico` (crate `ico`), BMP (crate `image`), optimisation `oxipng` (lib). `icon-small.svg` pour 16–32 px, `icon.svg` au-delà.

| Cible | Sorties |
|---|---|
| Windows | `icon.ico` (16, 20, 24, 32, 40, 48, 64, 256), icônes installeur et désinstalleur |
| Linux | PNG `hicolor` 16 à 512 + `scalable/apps/u-fetch.svg` |
| Tauri | jeu attendu par `tauri.conf.json` dans `apps/desktop/src-tauri/icons/` (remplace les icônes provisoires) |
| NSIS | en-tête 150 × 57, latérale 164 × 314, BMP |
| WiX | bannière 493 × 58, fond 493 × 312, BMP |
| Site | `favicon.ico`, `favicon.svg`, `apple-touch-icon.png` (180), `og-image.png` (1200 × 630) par langue |
| PWA | 192, 512, variante maskable, `manifest.webmanifest` |

La commande échoue si une source manque ou si une sortie n'a pas la bonne taille.

### UI
- `packages/ui/src/icons.tsx` charge `assets/protocols/*.svg` (`?raw`, une seule source) et les enregistre (`protocol.graphql`, …) ; `PROTOCOLS` liste les protocoles connus.
- `packages/ui/src/illustrations.tsx` : `<Illustration name>` charge `assets/illustrations/*.svg` à la demande (un fichier par illustration dans le build), `aria-hidden`, message porté par le texte traduit.

### Captures (`cargo xtask screenshots`)
Playwright pilote l'UI en mode navigateur avec un `Transport` simulé et une collection de démonstration ; captures en/fr/es × clair/sombre dans `apps/docs/` (plan 25). Jamais retouchées. Peut attendre que le plan 25 existe.

## Règles
- Images embarquées dans l'app < 1 Mo au total.
- Texte alternatif traduit sur le site ; contraste vérifié.

## Tests
- Unitaires xtask : dimensions des sorties, échec sur source manquante.
- Vitest : chaque protocole connu a une entrée dans le registre.

## Critères d'acceptation
- [x] `cargo xtask icons` génère toutes les déclinaisons du §3 à partir des seules sources SVG, sous Windows et sous Linux : 24 images, identiques octet pour octet, sauf l'image de partage dont le texte suit les polices du système.
- [x] L'icône de l'app est nette à 16, 32 et 256 px sous Windows (vue agrandie le 25/12/2026).
- [ ] L'icône de l'app est nette dans GNOME et KDE. (Fichiers `hicolor` identiques à ceux de Windows ; à voir dans une vraie session de bureau Linux.)
- [x] Les installeurs NSIS et MSI affichent leurs images aux bonnes dimensions : latérale 164 × 314, en-tête 150 × 57, fond WiX 493 × 312 (fenêtres mesurées et vues le 25/12/2026).
- [x] Chaque protocole a son icône dans le registre ; aucune icône n'est importée hors du registre.
- [x] Les illustrations suivent le schéma de couleurs actif, y compris en contraste élevé (currentColor et variables `--uf-color-*`, test Vitest).
- [x] Le favicon, l'image de partage et les icônes PWA sont présents dans le build du site et de la version web.

Note : « §3 » = tableau des sorties de `cargo xtask icons` ci-dessus.
