# 07 : Identité visuelle et coque de l'interface

> Jetons de design, icônes Lucide, polices par zone, et la coque commune à tous les écrans : disposition, onglets, palette de commandes, raccourcis. Tous les écrans suivants s'appuient dessus.

**Phase :** P1 · **Dépend de :** [01](01-socle-monorepo.md), [06](06-i18n.md) · **Suite :** [08 Icônes et images](08-icones-images.md), [09 Paramètres](09-parametres.md), [10 Schémas de couleurs](10-schemas-couleurs.md)

## 1. Jetons de design
- Couleurs, espacements, rayons, tailles de police et d'icônes définis comme **jetons**, appliqués en **variables CSS** (pas de runtime CSS-in-JS).
- Le thème CodeMirror est dérivé des mêmes jetons.
- Deux densités : `compact` (icônes 16 px) et `comfortable` (20 px).
- Les schémas de couleurs (plan 10) ne font que fournir des valeurs pour ces jetons.

## 2. Icônes : Lucide
- **Une seule famille** dans l'app et sur le site : [Lucide](https://lucide.dev) (ISC). `lucide-solid` dans l'app, `lucide-react` sur le site.
- **Registre centralisé** `packages/ui/src/icons.ts` : des noms sémantiques (`protocol.websocket`, `git.branch`, `action.send`, `status.error`, `env.protected`…) pointent vers les composants Lucide. Les écrans n'importent jamais une icône directement.
- **Icônes manquantes** (GraphQL, gRPC, Socket.IO, MQTT, SOAP…) : dessinées **dans le style Lucide** par le plan [08](08-icones-images.md) (sources dans `assets/protocols/`, composants dans `packages/ui/src/icons/custom/`), enregistrées dans le même registre.
- Le trait suit la couleur du texte ou un jeton (méthodes HTTP, statuts, environnement).
- Import par icône (tree-shaking), SVG en ligne, sans police d'icônes ni requête.
- **Accessibilité :** icône décorative en `aria-hidden` ; bouton à icône seule avec `aria-label` traduit et infobulle. L'information n'est jamais portée par l'icône seule.

## 3. Polices par zone
Chaque zone a **sa propre police**. Les défauts sont volontairement différents, pour distinguer d'un coup d'œil ce qu'on écrit, ce qu'on reçoit et ce qui est journalisé.

| Zone | Clé | Couvre | Défaut | Taille / interligne |
|---|---|---|---|---|
| Interface | `fonts.ui` | Menus, arbre, onglets, formulaires, paramètres | **Inter** | 13 / 1,4 |
| Éditeurs | `fonts.editor` | URL, headers, body, scripts, GraphQL, XML, YAML, automatisations | **JetBrains Mono** (ligatures) | 13 / 1,5 |
| Sortie | `fonts.output` | Body de réponse, visualiseur, vue tableau, diff de réponses | **IBM Plex Mono** | 13 / 1,5 |
| Console et journaux | `fonts.console` | Console des scripts, journal temps réel, sortie du runner, vue brute | **Cascadia Code** | 12 / 1,4 |

- Réglables par zone : famille, taille, interligne, ligatures, graisse. `Ctrl` + molette ou `Ctrl` `+`/`-` zooment la zone qui a le focus.
- **Polices fournies** (SIL OFL, WOFF2 variables, latin + latin étendu, **aucun téléchargement**) : Inter, IBM Plex Sans, Geist, Noto Sans ; JetBrains Mono, IBM Plex Mono, Cascadia Code, Fira Code, Geist Mono, Source Code Pro. Licences livrées dans `licenses/`.
- **Polices système** : liste fournie par le cœur (`fontdb`). Police introuvable : repli sur le défaut de la zone, avec un avertissement.
- Défauts préchargés au démarrage ; les autres chargées à la première sélection. Coût total ≈ 3 Mo, compris dans le budget de l'installeur.

## 4. Coque de l'interface
- Disposition : barre latérale (collections, arbre, historique, git), zone d'onglets, vue scindée requête/réponse (horizontale ou verticale, tailles mémorisées), barre d'état.
- **Onglets** : épinglés, aperçu (onglet temporaire), fermeture des autres, réouverture du dernier fermé ; état restauré au redémarrage (SQLite local). Plusieurs fenêtres.
- **Palette de commandes** (`Ctrl+K`) : toutes les actions, les requêtes et les collections, recherche floue (`nucleo` côté cœur).
- **Raccourcis** : tout est faisable au clavier ; raccourcis remappables (le remappage arrive avec le plan 09).
- Accessibilité : rôles ARIA, ordre de focus, compatible lecteurs d'écran.

## Critères d'acceptation
- [ ] Les quatre zones ont leur police par défaut et se règlent séparément, avec effet instantané.
- [ ] Aucune requête réseau pour charger une police ou une icône (test hors ligne).
- [ ] Aucun écran n'importe Lucide directement (lint).
- [ ] Onglets, palette et raccourcis fonctionnent au clavier seul ; contrôle `axe-core` sans erreur.
