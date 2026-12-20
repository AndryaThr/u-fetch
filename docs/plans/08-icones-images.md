# 08 : Icônes et images de l'application

> Créer tous les visuels dont l'application, les installeurs, le site et la version web ont besoin : logo et icône de l'app, icônes de protocoles, illustrations, images des installeurs, favicon, images de partage et captures d'écran. **Une source SVG par visuel**, toutes les déclinaisons générées par une commande, rien de téléchargé à l'exécution.

**Phase :** P1 · **Dépend de :** [07](07-identite-visuelle.md) (jetons, style Lucide) · **Utilisé par :** [24 Installeurs](24-packaging-local.md), [25 Site](25-site-documentation.md), [66 Version web](66-web-socle.md)

## 1. Organisation
```
assets/
├── brand/                 ← logo et icône de l'app (sources SVG)
│   ├── logo.svg           ← logo complet (symbole + nom)
│   ├── icon.svg           ← symbole seul, grande taille
│   ├── icon-small.svg     ← symbole simplifié pour 16-32 px
│   └── icon-mono.svg      ← version monochrome
├── protocols/             ← icônes de protocoles (style Lucide)
├── illustrations/         ← états vides, accueil, erreurs
├── installer/             ← sources des images NSIS et WiX
└── generated/             ← sorties de `cargo xtask icons` (ignoré par git, sauf ce que Tauri exige)
```
- Les **SVG sont la source de vérité** et sont commités. Les PNG, ICO et BMP en sont générés.
- Création dans n'importe quel éditeur vectoriel (Inkscape, Figma…) ; seul le SVG nettoyé (`svgo`) est commité, avec un fichier `assets/README.md` qui décrit la grille, les couleurs et les règles.

## 2. Logo et icône de l'application
- Un symbole simple et lisible à 16 px, avec une **version simplifiée** dédiée aux petites tailles (16 à 32 px), plutôt qu'une réduction du grand format.
- Variantes : couleur (accent du schéma u-fetch), monochrome (barre des tâches à fort contraste, documents), sur fond clair et sur fond sombre.
- Vérifié sur fond clair et sombre, en contraste élevé, et dans la barre des tâches de Windows comme dans les docks GNOME et KDE.

## 3. Déclinaisons générées (`cargo xtask icons`)
Générées avec `resvg` (rendu SVG en Rust) et `tauri icon`, puis optimisées (`oxipng`).

| Cible | Fichiers |
|---|---|
| Windows | `icon.ico` (16, 20, 24, 32, 40, 48, 64, 256 px), icônes de l'installeur et du désinstalleur |
| Linux | PNG `hicolor` 16 à 512 px + `scalable/apps/u-fetch.svg`, icône de l'AppImage et du `.desktop` |
| Tauri | Jeu d'icônes attendu par `tauri.conf.json` |
| Installeur NSIS | Image d'en-tête (150 × 57) et image latérale de l'assistant (164 × 314), en BMP |
| Installeur MSI (WiX) | Bannière (493 × 58) et fond de dialogue (493 × 312), en BMP |
| Site | `favicon.ico`, `favicon.svg`, `apple-touch-icon.png` (180 px), `og-image.png` (1200 × 630) par langue |
| Version web (PWA) | Icônes 192 et 512 px, variante *maskable*, `manifest.webmanifest` |

Les dimensions des images NSIS et WiX sont vérifiées par la commande, qui échoue si une source manque ou si une sortie n'a pas la bonne taille.

## 4. Icônes de protocoles et icônes manquantes de Lucide
- GraphQL, gRPC, Socket.IO, MQTT, SOAP, SSE, MCP, LLM, WebSocket (si l'icône Lucide ne convient pas) : dessinées **dans le style Lucide** (grille 24 px, trait 2 px, extrémités et angles arrondis, `currentColor`), puis enregistrées dans le registre `packages/ui/src/icons.ts` du plan [07](07-identite-visuelle.md#2-icônes--lucide).
- Ce sont des **pictogrammes évocateurs**, pas les logos officiels des projets : on évite ainsi les questions de marque, et l'ensemble reste homogène.
- Mêmes icônes, en SVG, sur le site de documentation.

## 5. Illustrations
- États vides et écrans d'information : aucune collection, collection vide, aucun historique, aucune réponse, recherche sans résultat, mode hors ligne, erreur de chargement, collection introuvable, accueil du premier lancement.
- Style trait proche de Lucide, **couleurs issues des jetons** (`currentColor` et variables CSS) : elles suivent automatiquement le schéma de couleurs et le contraste élevé.
- SVG en ligne, chargés à la demande ; décoratives (`aria-hidden`), le message est toujours porté par le texte traduit.

## 6. Captures d'écran du site
- `cargo xtask screenshots` : Playwright pilote l'UI en mode navigateur (IPC simulée, collection de démonstration du backend de test) et produit les captures **dans les trois langues, en clair et en sombre**.
- Les captures sont régénérées quand l'UI change ; jamais retouchées à la main.

## 7. Règles communes
- **Hors ligne :** tout est embarqué dans l'app et le site ; aucune image distante.
- **Poids :** l'ensemble des images embarquées dans l'app reste sous 1 Mo (compris dans le budget de l'installeur, < 25 Mo).
- **Licence :** visuels créés pour le projet, sous la même licence que le code ; les règles d'usage du nom et du logo sont indiquées dans `assets/README.md`.
- **Accessibilité :** texte alternatif traduit pour les images du site ; contraste vérifié pour le logo et les icônes.

## Critères d'acceptation
- [ ] `cargo xtask icons` génère toutes les déclinaisons du §3 à partir des seules sources SVG, sous Windows et sous Linux.
- [ ] L'icône de l'app est nette à 16, 32 et 256 px sous Windows, et dans GNOME et KDE.
- [ ] Les installeurs NSIS et MSI affichent leurs images aux bonnes dimensions.
- [ ] Chaque protocole a son icône dans le registre ; aucune icône n'est importée hors du registre.
- [ ] Les illustrations suivent le schéma de couleurs actif, y compris en contraste élevé.
- [ ] Le favicon, l'image de partage et les icônes PWA sont présents dans le build du site et de la version web.
