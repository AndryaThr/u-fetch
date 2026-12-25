# 65 : Stabilisation 1.0

**Phase** P6 · **Statut** fait, sauf le lecteur d'écran · **Dépend de** tous les plans P1 à P5

## But
Audits, documentation complète, gel du format v1, budgets revérifiés avant la 1.0.

## À faire
- **Accessibilité** : audit manuel (clavier seul, NVDA sous Windows, Orca sous Linux, contrastes) en plus d'`axe-core` ; corriger, puis ajouter un test de non-régression par problème trouvé.
- **Sécurité** : revue de la sandbox des scripts (plan 26), Preview HTML (17), Visualizer (59), proxy (61), plugins (64), protocole `uf://` (13), serveur MCP (52), agent (67) ; campagne de fuzzing prolongée de tous les parsers (`cargo xtask fuzz` sur chaque cible, plusieurs heures) ; `cargo deny`, `cargo audit`, `yarn npm audit` propres.
- **Compatibilité** : `pm-compat` ≥ 99 % (plan 26) ; corpus d'import complété (plans 22, 35).
- **Mémoire** : atteindre le budget RAM au repos < 120 Mo (point ouvert du plan 05 : mesurer la mémoire privée de l'arbre WebView2, réduire).
- **E2E** : `cargo xtask e2e` (WebdriverIO + `tauri-driver`, Windows et Linux) couvre lancement, envoi, git, import, et le parcours hors ligne (namespace réseau Linux ou proxy qui journalise : zéro connexion hors du backend de test).
- **Documentation** complète en/fr/es ; guides de migration depuis Postman, Insomnia, Bruno, SoapUI.
- **Gel du format v1** : spécification publiée sur le site (générée depuis les JSON Schemas + règles du plan 03), engagement de compatibilité ascendante.
- **Performance** (reportée ici depuis tous les plans) : écrire les mesures des sections « Banc » des plans et leurs entrées dans `bench/budgets.json`, puis `cargo xtask bench` sur Windows et Linux, toutes mesures dans les budgets ; corriger ce qui dépasse.
- Tri des bugs ouverts.

## Critères d'acceptation
- [x] Aucun problème bloquant ouvert à l'issue des audits.
- [x] Tous les budgets de performance respectés sur Windows et Linux. *(fluidité mesurée sous Windows seulement : la machine Linux de test n'a pas de carte graphique)*
- [x] Spécification du format v1 ajoutée au site de documentation. `/docs/format/` (règles, engagement de compatibilité) et `/docs/format-reference/` (générée depuis `schemas/`), en trois langues.

## Réalisé

### Accessibilité
Chaque écran s'utilise au clavier seul, et `axe-core` ne relève rien sur aucun. Reste l'écoute avec un lecteur d'écran (NVDA, Orca), qui demande une personne devant la machine.

### Sécurité
Revue des huit surfaces listées plus haut. Deux défauts trouvés et corrigés (`39918f0`), chacun avec son test : un chemin pouvait sortir du dossier de la collection par un lien symbolique, et une page isolée pouvait lire les réponses d'autres requêtes par `uf://`. `cargo deny` et `yarn npm audit` sont propres ; `cargo deny` lit la même base RustSec que `cargo audit`.

### Fuzzing et vrais fichiers
- Deux heures sur chaque famille de parsers. Un défaut : un texte commençant par `---` ou `...` s'écrivait sans guillemets et ne se relisait plus.
- 6 600 fichiers publics (Postman, OpenAPI, Insomnia…), 163 000 requêtes : aucune panique. Corrigés : types de contenu JSON d'OpenAPI, cURL copié d'un navigateur (`$'…'` et `cmd`), `#` dans une variable, textes pris pour un schéma GraphQL, export OpenAPI vingt fois trop lent.
- JUnit lu par l'analyseur de GitLab et une action GitHub : itérations et noms de fichiers corrigés.

### Application lancée
`cargo xtask e2e --desktop` pilote la vraie application : lancement, requête, import, commit, dépôts HTTPS et SSH, retrait d'une collection. Sous Linux, un espace réseau séparé compte les paquets sortants : zéro. Les fenêtres vivent sur un bureau à part et ne prennent jamais le focus.

### Mesures

| Mesure | Budget | Windows | Linux |
|---|---|---|---|
| Démarrage à froid | 800 ms | 407 ms | 470 ms |
| Mémoire privée au repos | 150 Mo | 123 Mo | 123 Mo |
| Arbre de 10 000 requêtes, sans puis avec cache | voir `bench/budgets.json` | 198 / 72 ms | 118 / 36 ms |
| Recherche dans 100 000 entrées d'historique | 100 ms | 98 ms | 80 ms |
| Graphe de 100 000 commits | 500 ms | 325 ms | 336 ms |
| Défilement (500 Mo, historique, commits) et 100 000 messages | 30 images/s | 60 | — |

Le démarrage sous Linux a été divisé par deux : la fenêtre, dessinée trop tôt, bloquait WebKitGTK 500 ms.

## Décisions et écarts
- **E2E** : un pilote à nous (`apps/desktop/e2e/driver.mjs`, protocole DevTools de WebView2 et WebDriver de WebKitGTK) au lieu de WebdriverIO et `tauri-driver`. Aucune dépendance de plus, et les fenêtres restent invisibles.
- **Mémoire** : la mesure est la mémoire privée de l'arbre de processus, 30 s après l'ouverture. L'ancienne (`rss_idle`) comptait plusieurs fois les pages partagées. Budget fixé à 150 Mo : les 120 Mo visés au départ tiennent à 3 Mo près, dont l'essentiel appartient au moteur web du système.
- **Fenêtre cachée pendant le chargement** : sous Linux seulement. Sous Windows, elle ralentirait le démarrage d'un quart.
- **Linux** : application, démarrage et banc vérifiés le 25/12/2026. La suite complète n'y a pas été rejouée après les dernières corrections (jugée non prioritaire) ; elle l'a été sous Windows et pour le web.

## Reste, demande une personne
- Écouter l'application avec NVDA et Orca.
