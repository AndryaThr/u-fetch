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

1. **Local d'abord, hors ligne.** Pas de compte, pas de télémétrie. Aucun appel réseau sans action de l'utilisateur ([garantie hors ligne](74-reference-qualite-performance-securite.md#3-garantie-hors-ligne)).
2. **La performance est une fonctionnalité.** Budgets chiffrés et mesurés dès P0 ; une régression fait échouer `cargo xtask bench`, puis bloque le merge une fois la CI en place ([budgets](74-reference-qualite-performance-securite.md#1-budgets-de-performance)).
3. **Les fichiers texte font foi.** Une requête = un fichier lisible, diffable et fusionnable. SQLite ne sert qu'au cache, à l'historique et à l'état local.
4. **Compatibilité.** Import et export des outils du même genre ; les scripts `pm.*` s'exécutent sans modification.
5. **Un seul moteur.** L'app et le CLI partagent le même cœur Rust.
6. **Gratuit pour toujours.** Double licence MIT / Apache-2.0, sans édition « Pro ».

## Décisions clés

Détail et justification : [73 Architecture](73-reference-architecture.md#6-décisions-darchitecture-adr).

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
- [ ] [08 Paramètres](08-parametres.md)
- [ ] [09 Schémas de couleurs, lot 1](09-schemas-couleurs.md#lot-1-p1)
- [ ] [10 Gestionnaire de collections](10-gestionnaire-collections.md)
- [ ] [11 Arbre de la collection et recherche](11-arbre-collection.md)
- [ ] [12 Éditeur et envoi de requêtes HTTP](12-editeur-requete-http.md)
- [ ] [13 Variables et environnements](13-variables-environnements.md)
- [ ] [14 Secrets (trousseau)](14-secrets.md)
- [ ] [15 Authentification de base](15-auth-base.md)
- [ ] [16 Visualiseur de réponse](16-visualiseur-reponse.md)
- [ ] [17 Historique et rejeu](17-historique.md)
- [ ] [18 Cookies](18-cookies.md)
- [ ] [19 GraphQL de base](19-graphql-base.md)
- [ ] [20 Git de base](20-git-base.md)
- [ ] [21 Import / export (socle)](21-import-export-socle.md)
- [ ] [22 Génération de code, lot 1](22-generation-code.md#lot-1-p1)
- [ ] [23 Installeurs et structure d'installation (build local)](23-packaging-local.md)
- [ ] [24 Site de documentation (contenu et build local)](24-site-documentation.md)

**Jalon MVP (local) :** une collection Postman réelle de plus de 500 requêtes s'importe et s'exécute ; cycle cloner → modifier → commiter → pousser sans quitter l'app ; budgets P1 respectés ; installeurs construits et testés en local sur Windows et Linux ; site construit en trois langues ; aucun appel réseau non initié.

## P2 : Scripts, runner, automatisations, CLI (7 semaines)

- [ ] [25 Scripts et API `pm.*`](25-scripts-pm.md)
- [ ] [26 Tests, assertions en un clic et snapshots](26-tests-assertions.md)
- [ ] [27 Authentification avancée](27-auth-avancee.md)
- [ ] [28 Certificats et proxy](28-certificats-proxy.md)
- [ ] [29 Collection Runner et rapports](29-runner.md)
- [ ] [30 Automatisations : étapes, sorties, temps](30-automatisations-etapes.md)
- [ ] [31 Automatisations : boucles et groupes](31-automatisations-boucles.md)
- [ ] [32 Automatisations : pagination, sorties fichier, reprise](32-automatisations-pagination-sorties.md)
- [ ] [33 CLI `ufetch` et profils](33-cli-profils.md)
- [ ] [34 Import / export étendu](34-import-export-etendu.md)
- [ ] [35 Diff et merge sémantiques](35-diff-merge-semantiques.md)
- [ ] [36 Gestionnaire git avancé](36-git-gestionnaire-avance.md)
- [ ] [37 Scan de secrets](37-scan-secrets.md)
- [ ] [38 Comparaison de réponses et matrice d'environnements](38-comparaison-reponses.md)
- [ ] [39 Mode watch](39-mode-watch.md)
- [ ] [09 Schémas de couleurs, lot 2](09-schemas-couleurs.md#lot-2-p2)
- [ ] [11 Rechercher et remplacer (lot P2)](11-arbre-collection.md#lot-p2--rechercher-et-remplacer)
- [ ] [14 Secrets d'équipe `age` (lot P2)](14-secrets.md#lot-p2--secrets-déquipe-age)
- [ ] [22 Génération de code, lot 2](22-generation-code.md#lot-2-p2)

**Jalon bêta (local) :** `pm-compat` ≥ 95 % ; résultats identiques à Newman sur le corpus ; `ufetch` < 20 Mo ; cas de référence des automatisations (login, pagination complète, délai, timeout, export CSV) ; merge sans conflit de deux modifications de champs différents.

## P3 : Protocoles et MCP (9 semaines)

- [ ] [40 Moteur de session temps réel](40-moteur-temps-reel.md)
- [ ] [41 WebSocket](41-websocket.md)
- [ ] [42 SSE](42-sse.md)
- [ ] [43 Socket.IO](43-socketio.md)
- [ ] [44 GraphQL avancé](44-graphql-avance.md)
- [ ] [45 SOAP complet](45-soap-complet.md)
- [ ] [46 gRPC](46-grpc.md)
- [ ] [47 MQTT](47-mqtt.md)
- [ ] [48 HTTP/3 et inspection bas niveau](48-http3-inspection.md)
- [ ] [49 Requêtes LLM](49-requetes-llm.md)
- [ ] [50 Client MCP](50-client-mcp.md)
- [ ] [51 Serveur MCP](51-serveur-mcp.md)

## P4 : Cycle de vie des API (6 semaines)

- [ ] [52 Éditeur OpenAPI/AsyncAPI et synchronisation](52-openapi-spec.md)
- [ ] [53 Inférence de schéma et contrats](53-contrats-schemas.md)
- [ ] [54 Serveur de mock](54-serveur-mock.md)
- [ ] [55 Documentation d'API générée](55-documentation-api.md)
- [ ] [56 Planificateur et recettes CI](56-planificateur.md)
- [ ] [57 Flows](57-flows.md)
- [ ] [58 Visualizer](58-visualizer.md)
- [ ] [59 Git : rebase interactif et blame sémantique](59-git-rebase-blame.md)
- [ ] [41 WebSocket : STOMP (lot P4)](41-websocket.md#lot-p4--stomp)
- [ ] [43 Socket.IO : msgpack (lot P4)](43-socketio.md#lot-p4)

## P5 : Innovations avancées (7 semaines)

- [ ] [60 Proxy de capture](60-proxy-capture.md)
- [ ] [61 Moteur de charge](61-moteur-charge.md)
- [ ] [62 Assistant IA local](62-assistant-ia.md)
- [ ] [63 Plugins WASM](63-plugins-wasm.md)
- [ ] [45 SOAP : WS-Security avancé (lot P5)](45-soap-complet.md#lot-p5--ws-security-avancé)
- [ ] [34 Import Paw et RAML (lot P5)](34-import-export-etendu.md#formats)

## P6 : Stabilisation (2 semaines)

- [ ] [64 Stabilisation 1.0](64-stabilisation.md)

## P7 : Version web (8 semaines)

- [ ] [65 Version web : socle](65-web-socle.md)
- [ ] [66 Version web : agent local et relais](66-web-agent.md)
- [ ] [67 Version web : git et synchronisation](67-web-git.md)

## P8 : CI GitHub, publication et déploiements (4 semaines)

- [ ] [68 Intégration continue (GitHub Actions)](68-ci-github.md)
- [ ] [69 Release et publication](69-release-publication.md)
- [ ] [70 Déploiement du site de documentation](70-deploiement-docs.md)
- [ ] [71 Signature, canaux et mises à jour](71-signature-canaux.md)
- [ ] [72 Déploiement de la version web](72-deploiement-web.md)

**Jalon 1.0 :** première release publique signée, installeurs sur GitHub Releases et sur le VPS, site et version web en ligne, CI obligatoire sur la branche principale.

---

## Références transverses

Ces documents ne sont pas des fonctions : ils s'appliquent à tous les plans.

- [73 Architecture](73-reference-architecture.md) : stack, crates, threads, IPC, conception pour la performance, ADR.
- [74 Qualité, performance, sécurité](74-reference-qualite-performance-securite.md) : budgets, stratégie de tests, garantie hors ligne, modèle de sécurité, licence.
- [75 Parité avec Postman](75-reference-parite-postman.md) : où chaque fonction de Postman est traitée, innovations, hors périmètre.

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
