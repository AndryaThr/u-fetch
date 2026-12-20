# u-fetch : index des plans

> Client API desktop **libre, gratuit et local**. Il reprend toutes les fonctions de Postman et en ajoute d'autres. Les performances passent en premier. Les collections sont versionnées dans **git** et peuvent être importées depuis les autres outils du même genre, ou exportées vers eux.

**Lecture :** un plan = une fonction. Les plans sont **numérotés dans l'ordre d'implémentation**. Chaque plan indique sa phase, ses dépendances et ses critères d'acceptation. Une case se coche quand **tous** les critères d'acceptation du plan sont remplis. Certains plans livrent une partie plus tard : ces « lots » ont leur propre case, dans la phase où ils sont livrés.

**Local d'abord :** les phases P0 à P7 se développent et se vérifient **entièrement en local**, avec les commandes `cargo xtask` ([01](01-socle-monorepo.md#vérification-locale-cargo-xtask)). Tout contrôle qu'un plan décrit « en CI » est d'abord une commande locale. La CI GitHub, la publication des installeurs et les déploiements sont regroupés à la fin, en P8.

## Vision

| Postman | u-fetch |
|---|---|
| Compte obligatoire, données dans le cloud | Aucun compte. Les données sont des fichiers dans un dossier |
| Collaboration payante | Collaboration par git (branches, PR, revue de code) |
| Electron : ~400-800 Mo de RAM | Rust + webview système. Objectif : < 120 Mo au repos |
| Newman (Node) pour la CI | `ufetch` CLI : le **même moteur** que l'app, en un seul binaire |
| Mocks et monitors hébergés | Mocks, planification et tests de charge en local |

## Principes non négociables

1. **Local d'abord, hors ligne.** Pas de compte, pas de télémétrie. Aucun appel réseau sans action de l'utilisateur ([garantie hors ligne](75-reference-qualite-performance-securite.md#3-garantie-hors-ligne)).
2. **La performance est une fonctionnalité.** Budgets chiffrés et mesurés dès P0 ; une régression fait échouer `cargo xtask bench`, puis bloque le merge une fois la CI en place ([budgets](75-reference-qualite-performance-securite.md#1-budgets-de-performance)).
3. **Les fichiers texte font foi.** Une requête = un fichier lisible, diffable et fusionnable. SQLite ne sert qu'au cache, à l'historique et à l'état local.
4. **Compatibilité.** Import et export des outils du même genre ; les scripts `pm.*` s'exécutent sans modification.
5. **Un seul moteur.** L'app et le CLI partagent le même cœur Rust.
6. **Gratuit pour toujours.** Double licence MIT / Apache-2.0, sans édition « Pro ».

## Décisions clés

Détail et justification : [74 Architecture](74-reference-architecture.md#6-décisions-darchitecture-adr).

| Sujet | Choix | Alternative écartée |
|---|---|---|
| Shell desktop | **Tauri 2** (Rust + webview système) | Electron (trop lourd) ; GPUI/egui (écosystème d'éditeurs trop pauvre) |
| UI | **SolidJS** + **CodeMirror 6** + listes virtualisées ; icônes **Lucide** ; polices par zone | React (re-rendus coûteux), Monaco (lourd) |
| Moteur HTTP | **libcurl** (curl-sys, statique) | hyper (NTLM/Kerberos/SigV4/proxys à refaire) |
| Scripts | **QuickJS** (rquickjs) + compatibilité `pm.*` | V8/deno_core (+30 Mo, démarrage lent), Boa |
| Format disque | **YAML canonique**, un fichier par requête | JSON (diffs illisibles), `.bru` (non standard) |
| Git | **gix** pour les lectures + **CLI `git`** pour le réseau ; un dépôt par collection | libgit2 seul |
| État local | **SQLite** (historique, cache, FTS5) | Fichiers JSON |
| CLI | `ufetch` (Rust), **profils JSON/YAML** aux clés identiques aux options, comme turbodl | Node/Newman |
| Plateformes | **Windows et Linux** ; installeurs construits en local, puis par GitHub Actions | macOS (non ciblé) |
| Documentation | Site pré-rendu en/fr/es, déployé sur le VPS comme turbodl et vault pass | Wiki, hébergeur tiers |
| Version web | Même application dans le navigateur (cœur WASM, stockage local, git synchronisé avec un dépôt au choix) | Seconde application |

**Calendrier indicatif** (2 développeurs à temps plein ; ×1,8 avec un seul) : P0 2,5 sem. · P1 9,5 sem. · P2 7 sem. · P3 9 sem. · P4 6 sem. · P5 7 sem. · P6 2 sem. · P7 8 sem. · P8 4 sem. Environ 55 semaines au total. Les releases publiques (alpha, bêta, 1.0) ne sont possibles qu'à partir de P8 ; avant, les jalons sont des versions locales.

---

## P0 : Fondations et spikes (2,5 semaines)

- [ ] [01 Socle du monorepo et vérification locale](01-socle-monorepo.md)
- [ ] [02 Spikes techniques](02-spikes-techniques.md)
- [ ] [03 Format de fichiers](03-format-fichiers.md)
- [ ] [04 Backend de test (socle)](04-backend-de-test.md)
- [ ] [05 Banc de performance](05-banc-performance.md)
- [ ] [06 Internationalisation](06-i18n.md)

## P1 : MVP HTTP + git (9,5 semaines)

- [ ] [07 Identité visuelle et coque de l'interface](07-identite-visuelle.md)
- [ ] [08 Icônes et images de l'application](08-icones-images.md)
- [ ] [09 Paramètres](09-parametres.md)
- [ ] [10 Schémas de couleurs, lot 1](10-schemas-couleurs.md#lot-1-p1)
- [ ] [11 Gestionnaire de collections](11-gestionnaire-collections.md)
- [ ] [12 Arbre de la collection et recherche](12-arbre-collection.md)
- [ ] [13 Éditeur et envoi de requêtes HTTP](13-editeur-requete-http.md)
- [ ] [14 Variables et environnements](14-variables-environnements.md)
- [ ] [15 Secrets (trousseau)](15-secrets.md)
- [ ] [16 Authentification de base](16-auth-base.md)
- [ ] [17 Visualiseur de réponse](17-visualiseur-reponse.md)
- [ ] [18 Historique et rejeu](18-historique.md)
- [ ] [19 Cookies](19-cookies.md)
- [ ] [20 GraphQL de base](20-graphql-base.md)
- [ ] [21 Git de base](21-git-base.md)
- [ ] [22 Import / export (socle)](22-import-export-socle.md)
- [ ] [23 Génération de code, lot 1](23-generation-code.md#lot-1-p1)
- [ ] [24 Installeurs et structure d'installation (build local)](24-packaging-local.md)
- [ ] [25 Site de documentation (contenu et build local)](25-site-documentation.md)

**Jalon MVP (local) :** une collection Postman réelle de plus de 500 requêtes s'importe et s'exécute ; cycle cloner → modifier → commiter → pousser sans quitter l'app ; budgets P1 respectés ; installeurs construits et testés en local sur Windows et Linux ; site construit en trois langues ; aucun appel réseau non initié.

## P2 : Scripts, runner, automatisations, CLI (7 semaines)

- [ ] [26 Scripts et API `pm.*`](26-scripts-pm.md)
- [ ] [27 Tests, assertions en un clic et snapshots](27-tests-assertions.md)
- [ ] [28 Authentification avancée](28-auth-avancee.md)
- [ ] [29 Certificats et proxy](29-certificats-proxy.md)
- [ ] [30 Collection Runner et rapports](30-runner.md)
- [ ] [31 Automatisations : étapes, sorties, temps](31-automatisations-etapes.md)
- [ ] [32 Automatisations : boucles et groupes](32-automatisations-boucles.md)
- [ ] [33 Automatisations : pagination, sorties fichier, reprise](33-automatisations-pagination-sorties.md)
- [ ] [34 CLI `ufetch` et profils](34-cli-profils.md)
- [ ] [35 Import / export étendu](35-import-export-etendu.md)
- [ ] [36 Diff et merge sémantiques](36-diff-merge-semantiques.md)
- [ ] [37 Gestionnaire git avancé](37-git-gestionnaire-avance.md)
- [ ] [38 Scan de secrets](38-scan-secrets.md)
- [ ] [39 Comparaison de réponses et matrice d'environnements](39-comparaison-reponses.md)
- [ ] [40 Mode watch](40-mode-watch.md)
- [ ] [10 Schémas de couleurs, lot 2](10-schemas-couleurs.md#lot-2-p2)
- [ ] [12 Rechercher et remplacer (lot P2)](12-arbre-collection.md#lot-p2--rechercher-et-remplacer)
- [ ] [15 Secrets d'équipe `age` (lot P2)](15-secrets.md#lot-p2--secrets-déquipe-age)
- [ ] [23 Génération de code, lot 2](23-generation-code.md#lot-2-p2)

**Jalon bêta (local) :** `pm-compat` ≥ 95 % ; résultats identiques à Newman sur le corpus ; `ufetch` < 20 Mo ; cas de référence des automatisations (login, pagination complète, délai, timeout, export CSV) ; merge sans conflit de deux modifications de champs différents.

## P3 : Protocoles et MCP (9 semaines)

- [ ] [41 Moteur de session temps réel](41-moteur-temps-reel.md)
- [ ] [42 WebSocket](42-websocket.md)
- [ ] [43 SSE](43-sse.md)
- [ ] [44 Socket.IO](44-socketio.md)
- [ ] [45 GraphQL avancé](45-graphql-avance.md)
- [ ] [46 SOAP complet](46-soap-complet.md)
- [ ] [47 gRPC](47-grpc.md)
- [ ] [48 MQTT](48-mqtt.md)
- [ ] [49 HTTP/3 et inspection bas niveau](49-http3-inspection.md)
- [ ] [50 Requêtes LLM](50-requetes-llm.md)
- [ ] [51 Client MCP](51-client-mcp.md)
- [ ] [52 Serveur MCP](52-serveur-mcp.md)

## P4 : Cycle de vie des API (6 semaines)

- [ ] [53 Éditeur OpenAPI/AsyncAPI et synchronisation](53-openapi-spec.md)
- [ ] [54 Inférence de schéma et contrats](54-contrats-schemas.md)
- [ ] [55 Serveur de mock](55-serveur-mock.md)
- [ ] [56 Documentation d'API générée](56-documentation-api.md)
- [ ] [57 Planificateur et recettes CI](57-planificateur.md)
- [ ] [58 Flows](58-flows.md)
- [ ] [59 Visualizer](59-visualizer.md)
- [ ] [60 Git : rebase interactif et blame sémantique](60-git-rebase-blame.md)
- [ ] [42 WebSocket : STOMP (lot P4)](42-websocket.md#lot-p4--stomp)
- [ ] [44 Socket.IO : msgpack (lot P4)](44-socketio.md#lot-p4)

## P5 : Innovations avancées (7 semaines)

- [ ] [61 Proxy de capture](61-proxy-capture.md)
- [ ] [62 Moteur de charge](62-moteur-charge.md)
- [ ] [63 Assistant IA local](63-assistant-ia.md)
- [ ] [64 Plugins WASM](64-plugins-wasm.md)
- [ ] [46 SOAP : WS-Security avancé (lot P5)](46-soap-complet.md#lot-p5--ws-security-avancé)
- [ ] [35 Import Paw et RAML (lot P5)](35-import-export-etendu.md#formats)

## P6 : Stabilisation (2 semaines)

- [ ] [65 Stabilisation 1.0](65-stabilisation.md)

## P7 : Version web (8 semaines)

- [ ] [66 Version web : socle](66-web-socle.md)
- [ ] [67 Version web : agent local et relais](67-web-agent.md)
- [ ] [68 Version web : git et synchronisation](68-web-git.md)

## P8 : CI GitHub, publication et déploiements (4 semaines)

- [ ] [69 Intégration continue (GitHub Actions)](69-ci-github.md)
- [ ] [70 Release et publication](70-release-publication.md)
- [ ] [71 Déploiement du site de documentation](71-deploiement-docs.md)
- [ ] [72 Signature, canaux et mises à jour](72-signature-canaux.md)
- [ ] [73 Déploiement de la version web](73-deploiement-web.md)

**Jalon 1.0 :** première release publique signée, installeurs sur GitHub Releases et sur le VPS, site et version web en ligne, CI obligatoire sur la branche principale.

---

## Références transverses

Ces documents ne sont pas des fonctions : ils s'appliquent à tous les plans.

- [74 Architecture](74-reference-architecture.md) : stack, crates, threads, IPC, conception pour la performance, ADR.
- [75 Qualité, performance, sécurité](75-reference-qualite-performance-securite.md) : budgets, stratégie de tests, garantie hors ligne, modèle de sécurité, licence.
- [76 Parité avec Postman](76-reference-parite-postman.md) : où chaque fonction de Postman est traitée, innovations, hors périmètre.

## Pratiques

- Une PR qui livre une fonction contient ses tests, sa documentation utilisateur en en/fr/es et les routes du [backend de test](04-backend-de-test.md) qui servent à la tester. `cargo xtask check` passe avant chaque commit.
- Conventional Commits, SemVer (app et CLI ensemble ; le format a sa propre version), branche principale protégée.

## Glossaire

- **Collection** : l'unité de travail. Un dossier, et par défaut **un dépôt git à elle seule**, qui contient ses requêtes, ses environnements, ses automatisations et ses réglages.
- **Workspace** : dans les documents de référence, le dossier d'une collection (synonyme, du point de vue du stockage).
- **IR** : la représentation interne canonique. Tous les imports et exports passent par elle.
- **Cœur** (`uf-core`) : la bibliothèque Rust partagée par l'app et le CLI.
- **Lot** : partie d'un plan livrée dans une phase ultérieure.
- **`cargo xtask`** : les commandes locales de vérification, de banc et de build ; la CI les réutilise telles quelles.
