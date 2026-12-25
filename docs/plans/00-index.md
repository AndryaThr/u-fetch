# u-fetch : fiche de travail pour l'IA

Client API desktop local, libre (MIT/Apache-2.0). Reprend Postman, sans compte ni cloud. Rust (cœur) + Tauri 2 + React 19. Collections = fichiers YAML dans un dépôt git.

> **Chantier en cours (22/12/2026)** : l'implémentation des fonctions est en pause. L'interface est reprise de zéro par le [plan 77](77-refonte-interface.md) — React + shadcn/ui + Radix + Tailwind 4 + TanStack à la place de SolidJS, et la disposition de Postman à la place de la coque actuelle. Aucun autre plan ne reprend tant que le 77 n'est pas clos : tous touchent un écran.

## Règles non négociables

1. **Aucun appel réseau** sans action de l'utilisateur. Pas de télémétrie, pas de CDN, polices et libs embarquées.
2. **Performance** : budgets chiffrés (tableau plus bas), vérifiés **à la fin seulement** (plan 65). Pendant les plans, on code sans pessimisation évidente (conception du plan 74), mais on n'écrit pas de mesure de banc et on ne bloque pas sur un budget.
3. **Les fichiers texte font foi.** SQLite = cache, historique, état local seulement.
4. **Un seul moteur** : toute logique dans `crates/`, l'UI n'est qu'une vue. Le CLI (plan 34) appelle le même `uf-core`.
5. **Aucun texte en dur** dans l'UI ni dans les erreurs : Fluent en/fr/es.
6. Plateformes : Windows et Linux. Pas de macOS.

## Carte du dépôt (état actuel)

```
crates/uf-model     types canoniques (IR), Node/Map, record! / string_enum!, auth (AuthConfig typée + variantes avancées), expect, snapshot, order (indexation fractionnaire), settings (AppSettings, builtin, CA/client/proxy), id (ulid), slug, CoreError. Aucune E/S. wasm32.
crates/uf-store     YAML strict (saphyr-parser) + émetteur canonique, Storage (FsStorage, MemStorage ; rename, remove, metadata), file (Kind, Item, ItemFile), collection (load/save/move_item), index (Index, IndexEntry, create/rename/duplicate/delete/move_to). wasm32.
crates/uf-core      façade : app_info, i18n (Lang, Localizer), body (LineIndex), fonts (system_fonts), search (fuzzy, content), settings (couches, provenance, SettingsStore, watch), collections (create/inspect, gestionnaire Collections, export/import), tree (collection ouverte : cache, reconcile, opérations, watch), request (effective, variables, auth), variables (environnements, overrides), secrets (trousseau, masquage), import (aperçu, écriture, export Postman), paths (dossiers de données, copie portable), lint, watch (surveillance regroupée), scripts (plan 26), assertion/snapshot (plan 27), oauth_tokens (chiffrés AES-GCM), send, runner (envoi complet partagé : Pipeline::prepare / complete, boucle de collection, plan 30), automation (étapes branchées sur Pipeline, rapports, plan 31 ; reprise, plan 33), output (écriture des fichiers de sortie). Seule crate appelée par l'app et le CLI.
crates/uf-script    sandbox QuickJS par thread, API pm.*, dialectes, bibliothèques embarquées et pm-compat (plan 26).
crates/uf-auth      OAuth 2/1, AWS SigV4, Hawk, EdgeGrid, JWT/ASAP : signatures et formulaires sans E/S (plan 28).
crates/uf-runner    Collection Runner portable : plan, données CSV/JSON, événements, annulation, rapports CLI/JSON/JUnit/HTML (plan 30, partiel) ; automatisations : expressions, extracteurs, exécuteur (plan 31), boucles, groupes, validation, lecture CSV/JSON en flux (plan 32), pagination, sorties fichier et reprise (plan 33).
crates/uf-vars      portées, résolution {{nom}} récursive, provenance et variables dynamiques $random* (plan 14). wasm32.
crates/uf-exec      exécution : moteur HTTP multi libcurl, BodyStore, schémas d'auth (plans 13, 16), auth avancée, NTLM/Negotiate, CA et certificats client, proxy (plans 28, 29).
crates/uf-convert   import/export (plan 22) : ir (Import, Report, Note, ext.<format>), detect/import, postman (import + export v2.1), insomnia, openapi (3.x, Swagger 2.0, JSON/YAML), har (import + export), curl, graphql_schema ; codegen (plan 23). wasm32.
crates/uf-db        SQLite (rusqlite bundled), migrations user_version. Db : base globale (collections, favoris, récents, globals, ui_state). LocalDb : .ufetch/local.db (index_cache, historique, cookies, jetons OAuth chiffrés, tests).
crates/uf-git       git par la CLI, ou par libgit2 (src/builtin) dans le navigateur : init, commit_all, clone (progression, annulation), toplevel, branch, remote_url, has_unpushed.
crates/uf-testkit   TestServer : lance tests/server pour les tests Rust (HTTPS, mTLS, certificats invalides, proxy : start_tls_suite).
apps/web            Version web : transports (src/transport-agent.ts, src/transport-wasm.ts), parcours Chrome sans fenêtre (`yarn workspace @u-fetch/web e2e`).
crates/uf-agent     `ufetch serve` : serveur de l'interface web, WebSocket des commandes, contrôle d'origine et jeton (plan 67).
crates/uf-core-wasm Le cœur entier pour le navigateur (WASI avec threads) ; hôte dans apps/web/src/core (plan 66).
crates/uf-app       Commandes de l'application (`#[command]`), sans hôte ; bindings TypeScript. Appelées par le bureau et l'agent.
apps/desktop        Tauri : src-tauri/src/lib.rs (fenêtres, dialogues, IPC), src/transport.ts (impl Tauri), src/main.ts.
packages/ui         UI React partagée (refonte du plan 77 en cours) : App.tsx, context.ts (useApp), i18n.ts, transport.ts (interface), bindings.ts (généré),
                    icons.tsx (registre <Icon>), theme/ (tokens.css, fonts.css + fonts/, fonts.ts, apply.ts + schemes/*.yaml), shell/ (Shell, TabBar, tabs,
                    CommandPalette, Splitter, keymap, Dialog), settings/ (settings.ts, SettingsView), collections/ (store,
                    CollectionsView, CollectionView, dialogs), tree/ (store, Tree virtualisé), search/ (SearchView), request/ (RequestEditor, AuthTab, BodyTab, CodeEditor…),
                    editor/ (extension variables), variables/ (environnements, diagnostics, secret manquant), views/, illustrations.tsx, uiState.ts (table ui_state),
                    runner/ (RunnerDialog : lancement, progression, résultats, rapports),
                    testing.ts (transport, paramètres et collections factices, axe).
locales/{en,fr,es}  app.ftl, languages.ftl, errors.ftl, settings.ftl, collections.ftl, request.ftl, variables.ftl, auth.ftl, lint.ftl, runner.ftl.
tests/server        backend de test Node (sans dépendance) : src/routes/*.js, test/*.test.js.
bench               uf-bench : benches criterion, src/bin/measure.rs, data.rs (générateurs), spikes/, budgets.json, baseline/<os>.json.
xtask               cargo xtask check | gen | bench | icons | fuzz | hooks.
assets/             sources SVG (brand, protocols, illustrations, installer) ; generated/ ignoré.
schemas/            JSON Schemas générés depuis uf-model.
```

À créer plus tard, seulement quand leur code arrive : `uf-mcp`, `uf-mock`, `uf-proxy`, `uf-load`, `apps/cli`, `apps/docs`, `tests/corpus`. Pas de crate vide. (`uf-auth`, `uf-script` et `uf-runner` existent désormais.)

Règles de dépendance : `uf-model` ne dépend de rien d'interne. Les crates de protocole ne se connaissent pas. Seul `uf-core` assemble. Tauri n'apparaît que dans `apps/desktop`. Une dépendance déclarée doit être utilisée (`cargo::unused_dependencies`). Crates portables (`uf-model`, `uf-store`, `uf-vars`, `uf-convert`, puis `uf-runner` et la logique de `uf-git`) : compilent en `wasm32-unknown-unknown`, aucun accès direct au disque, réseau, SQLite ou trousseau.

## Commandes

| Commande | Rôle |
|---|---|
| `cargo xtask check` | Tout le contrôle, à lancer avant chaque commit : fmt, clippy `-D warnings` (`--all-targets --all-features`), tests, wasm32, cargo-deny, yarn lint/typecheck/vitest, build vite + aucune URL externe dans `dist/`, contraste WCAG des schémas de couleurs, `node --test` du backend, audit npm, traductions. |
| `cargo xtask gen` | Régénère les fichiers générés (`UF_UPDATE_GENERATED=1`) : `schemas/*.schema.json`, `packages/ui/src/bindings.ts` et les bibliothèques de scripts (`crates/uf-script/js/dist`). |
| `cargo xtask bench [--only <filtre>] [--save-baseline]` | Banc ; échec si régression > 20 % ou budget dépassé. |
| `cargo xtask icons` | Icônes et images (ICO, PNG, BMP, favicon, PWA, images de partage) depuis `assets/**/*.svg` ; écrit `assets/generated/` et `apps/desktop/src-tauri/icons/`. |
| `cargo xtask fuzz [secondes]` | Fuzzing par mutation du parseur YAML. |
| `yarn tauri dev` | Lance l'app. |
| `cd tests/server && npm start` | Backend de test sur `http://127.0.0.1:4010`. |

Windows : toolchain MSVC (`rustup override set stable-x86_64-pc-windows-msvc`). Python écrit en CRLF par défaut : ouvrir avec `newline='\n'`.

## Routine pour chaque plan

1. Lire le plan, vérifier que ses dépendances sont cochées dans la liste plus bas.
2. Code dans la bonne crate ; types disque dans `uf-model` via `record!`, lecture/écriture via `uf-store`.
3. Commande fine `#[command]` dans `crates/uf-app/src/lib.rs` (ajouter à `commands()`), méthode ajoutée à l'interface `Transport` (`packages/ui/src/transport.ts`) et au transport factice (`packages/ui/src/testing.ts`) ; `packages/ui/src/client.ts` seulement si le nom ou les arguments diffèrent de la commande.
4. Routes du backend de test nécessaires + leurs tests `node:test`.
5. Clés Fluent dans les 3 langues. Erreurs : `CoreError::new("code").arg(..)` → clé `error-<code>` dans `locales/*/errors.ftl`. Un nouveau fichier `.ftl` côté Rust doit être ajouté à `Lang::sources()` (`crates/uf-core/src/i18n.rs`).
6. Tests (unitaires + intégration avec `uf_testkit::TestServer`). Section « Banc » et critères de performance du plan : reportés au plan 65, laissés décochés avec la mention « perf : plan 65 » ; ils ne bloquent pas la case du plan.
7. `cargo xtask check` vert.
8. Cocher les critères du plan (une case ne se coche que si c'est vérifié ; noter « Linux à vérifier » si seul Windows l'est) et la case du plan ici quand tous ses critères le sont.
9. Commit par étape testée : Conventional Commits en français, `git commit -s`, ligne `Co-Authored-By`. Ne jamais pousser sans demande.

## Conventions de code

- **Erreurs** : `uf_model::CoreError { code, args }`, code stable en kebab-case. Le texte est produit par `Localizer::error` (Rust) ou `t()` (UI). `--json` du CLI renvoie le code.
- **Format disque** : voir plan 03. Nouveau type de fichier = `record!` dans `uf-model/src/collection.rs` (ou un module voisin) + variante de `Kind`/`Item` dans `uf-store/src/file.rs` + fichiers du corpus `crates/uf-store/tests/canonical/` + `cargo xtask gen` pour son schéma. Les attributs `#[schemars(...)]` s'écrivent à la main sur les champs.
- **Macro `record!`** : genres de champ `req`, `opt`, `list`, `def(valeur)` ; clés inconnues conservées ; ordre des clés = ordre de déclaration.
- **IPC** : petits payloads typés (specta) ; flux par `tauri::ipc::Channel` (regrouper les messages : ≈ 48 000 msg/s max) ; gros volumes par le protocole `uf://` (identifiants connus du cœur, jamais de chemin).
- **UI** : l'UI n'importe jamais `@tauri-apps/*` (règle oxlint). Toute opération > 16 ms hors du thread UI ; > 100 ms : progression + annulation.
- **Sécurité** : XML sans DTD ni entités externes ; aucun script exécuté à l'ouverture d'une collection non approuvée ; secrets jamais écrits dans les fichiers ni l'historique par défaut ; capabilities Tauri minimales.
- **Lints** : `unsafe_code = deny` ; exception locale commentée seulement (ex. bytecode QuickJS).

## Budgets de performance

Machine de référence : 4 cœurs, 16 Go, SSD. Pas une priorité : toutes ces mesures s'écrivent et se vérifient au plan 65. La colonne « Plan » indique d'où vient la fonction mesurée.

| Mesure | Budget | Plan |
|---|---|---|
| Démarrage à froid jusqu'à `ui_ready` (1 000 requêtes) | < 800 ms | P1 (mesure `startup/ui_ready` existe) |
| Démarrage à chaud (cache d'index) | < 500 ms | 12 (cache d'index) |
| RAM au repos (process + webview), 1 000 requêtes, 5 onglets | < 250 Mo | P1 (mesure `startup/rss_idle` existe) |
| Ouverture de 10 000 requêtes sans cache | < 1,5 s (store seul : < 500 ms, mesuré 275 ms) | 12 |
| Surcoût d'envoi vs `curl` (p50) | < 2 ms | 13 |
| Frappe → affichage dans l'éditeur | < 32 ms | 13 |
| Réponse JSON 500 Mo | 30 fps, RAM < +200 Mo | 17 |
| Script pre-request simple | < 5 ms | 26 |
| Runner : 1 000 requêtes avec tests | < 5 s | 30 |
| Git : 100 000 commits, premier écran | < 500 ms | 21 |
| Précision du délai d'automatisation | < 50 ms | 31 |
| Export paginé 1 M éléments | mémoire < +100 Mo | 33 |
| 100 000 messages WebSocket | 30 fps, mémoire bornée, aucune perte | 41 |
| Binaire `ufetch` | < 100 Mo | 34 |
| Installeur | < 40 Mo | 24 |
| Mock | > 10 000 req/s | 55 |
| Moteur de charge | > 10 000 req/s, écart < 20 % avec `oha` | 62 |

## Points ouverts connus

- Linux jamais vérifié (plans 01, 02 libcurl `static-ssl`, 05, 07 `system_fonts`).
- Les icônes ne s'affichaient pas dans l'app lancée alors que Vitest passait (`lucide-solid` + optimiseur de dépendances Vite) : diagnostic et parade au [plan 77](77-refonte-interface.md), §10. Enseignement retenu : une vérification à l'œil dans l'app lancée est exigée, les tests ne la remplacent pas.
- Les barèmes de performance ont été détendus d'un facteur 1,5 à 2 le 22/12/2026, pour absorber le passage à React et rendre atteignables les deux budgets dépassés (RSS au démarrage, mémoire de la webview sur un body de 500 Mo).
- NTLM est activé dans libcurl statique (define `CURL_ENABLE_NTLM` via CFLAGS, plan 28), et Negotiate sous Linux par la feature `spnego` ; les deux sont validés contre un domaine Samba par `cargo xtask e2e`. Reste à essayer : Negotiate sous Windows, sur un poste relié à un domaine.
- Plan 30 partiel : glisser-déposer de l'ordre dans l'UI, Newman sur la collection `auth` et validation JUnit en CI restent à faire.
- `yarn npm audit` est vert depuis le 22/12/2026 : `css-what`, `parse5` et `domutils` sont imposés à `cheerio` par `resolutions` (`package.json`), `csv-parse` et `uuid` sont à jour. Seul l'avis « `crypto-js` n'est plus maintenu » est ignoré (`.yarnrc.yml`) : les scripts Postman l'exigent. Une faille publiée ferait échouer l'audit.
- Webview : +110 à +150 Mo sur un body de 500 Mo (budget relevé à +200, plan 17) : tient désormais dans le budget, à reconfirmer après la refonte (plan 77).
- RSS au démarrage : 368 Mo mesurés (arbre WebView2, pages partagées comptées) contre 250 Mo visés : mesurer la mémoire privée plutôt que l'arbre partagé, puis réduire (plans 77, 65).
- Les mesures du banc sont bruitées : refaire la référence sur une machine calme.

## Plans

Un plan = une fonction, dans l'ordre d'implémentation. Une case se coche quand tous ses critères sont remplis. Un « lot » est une partie d'un plan livrée plus tard.

### P0 : fondations
- [x] [01 Socle du monorepo](01-socle-monorepo.md)
- [x] [02 Spikes techniques](02-spikes-techniques.md)
- [x] [03 Format de fichiers](03-format-fichiers.md)
- [x] [04 Backend de test (socle)](04-backend-de-test.md)
- [x] [05 Banc de performance](05-banc-performance.md)
- [x] [06 Internationalisation](06-i18n.md)

### P1 : MVP HTTP + git
- [ ] [07 Identité visuelle et coque](07-identite-visuelle.md) (rouvert : jetons et polices conservés, coque et styles refaits par le [plan 77](77-refonte-interface.md))
- [ ] [08 Icônes et images](08-icones-images.md) (fait sauf vérifications Linux, installeurs au plan 24, site au plan 25)
- [x] [09 Paramètres](09-parametres.md)
- [x] [10 Schémas de couleurs, lot 1](10-schemas-couleurs.md#lot-1-p1)
- [x] [11 Gestionnaire de collections](11-gestionnaire-collections.md) (Linux et app lancée à vérifier)
- [x] [12 Arbre de la collection et recherche](12-arbre-collection.md) (bancs au plan 65 ; Linux et app lancée à vérifier)
- [x] [13 Éditeur et envoi HTTP](13-editeur-requete-http.md)
- [x] [14 Variables et environnements](14-variables-environnements.md) (Windows ; Linux et app lancée à vérifier)
- [x] [15 Secrets (trousseau)](15-secrets.md) (Windows ; Linux et app lancée à vérifier)
- [x] [16 Authentification de base](16-auth-base.md) (Windows ; Linux et app lancée à vérifier)
- [x] [17 Visualiseur de réponse](17-visualiseur-reponse.md) (mesures 500 Mo et JSONPath en flux : plan 65 ; jq et exemples : voir écarts)
- [x] [18 Historique et rejeu](18-historique.md) (banc 100k : plan 65 ; app lancée à vérifier)
- [x] [19 Cookies](19-cookies.md) (Windows ; Linux et app lancée à vérifier)
- [x] [20 GraphQL de base](20-graphql-base.md) (app lancée à vérifier)
- [x] [21 Git de base](21-git-base.md) (banc 100k : plan 65 ; askpass, console, badges, barre d'état : voir écarts)
- [x] [22 Import / export (socle)](22-import-export-socle.md) (collection Postman générée de 520 requêtes ; export Postman réel à rejouer ; Bruno, import incrémental, glisser-déposer : voir écarts ; app lancée à vérifier)
- [x] [23 Génération de code, lot 1](23-generation-code.md#lot-1-p1) (curl, fetch, python-requests)
- [x] [24 Installeurs (build local)](24-packaging-local.md) (Windows : NSIS installé/lancé/désinstallé par `--test` ; MSI (admin) et Linux à vérifier ; PATH, protocole, menu dossier : voir écarts)
- [ ] [25 Site de documentation](25-site-documentation.md) (site statique trilingue et build faits ; stack React/Vite et recherche à faire)
- [ ] [77 Refonte de l'interface : React + shadcn, design Postman](77-refonte-interface.md) (en cours : socle React, jetons Tailwind, coque, écrans, aides à la saisie, nettoyage, parcours au clavier et relecture Linux faits ; reste la comparaison Postman ; rouvre 07 ; bloque tous les plans qui touchent un écran)

Jalon MVP : collection Postman réelle > 500 requêtes importée et exécutée ; cloner → modifier → commiter → pousser dans l'app ; budgets P1 tenus ; installeurs testés sur Windows et Linux ; site en 3 langues ; zéro appel réseau non initié.

### P2 : scripts, runner, automatisations, CLI

> Point d'étape au 21/12/2026 : **26 et 27 sont faits** (avec les réserves indiquées). **28 et 29 sont finis depuis le 22/12/2026, 30 est partiel** : ses critères restants sont notés sur sa ligne et dans son plan. Le runner (30) est désormais branché sur le cœur et sur l'UI ; il ne lui manque que `ufetch run` (plan 34), Newman et le banc.

- [x] [26 Scripts `pm.*`](26-scripts-pm.md) (Windows ; Linux et app lancée à vérifier ; banc : plan 65)
- [x] [27 Tests, assertions, snapshots](27-tests-assertions.md) (Windows ; Linux et app lancée à vérifier)
- [x] [28 Authentification avancée](28-auth-avancee.md)
- [x] [29 Certificats et proxy](29-certificats-proxy.md) (WPAD et rejeu : voir écarts)
- [ ] [30 Collection Runner](30-runner.md) (partiel : boucle, données, contrôles, rapports, intégration au cœur, UI et CLI ; Newman vérifié sauf la collection `auth`, banc à faire)
- [x] [31 Automatisations : étapes](31-automatisations-etapes.md) (export aux plans 22/35, banc au plan 65)
- [x] [32 Automatisations : boucles](32-automatisations-boucles.md)
- [x] [33 Automatisations : pagination, sorties](33-automatisations-pagination-sorties.md) (export vérifié sous Newman au plan 35)
- [x] [34 CLI `ufetch` et profils](34-cli-profils.md) (images Docker et installeurs du bureau à reconstruire)
- [x] [35 Import / export étendu](35-import-export-etendu.md) (Linux à vérifier)
- [x] [36 Diff et merge sémantiques](36-diff-merge-semantiques.md) (Linux à vérifier)
- [x] [37 Gestionnaire git avancé](37-git-gestionnaire-avance.md) (Windows ; Linux et app lancée à vérifier ; scan de secrets branché)
- [x] [38 Scan de secrets](38-scan-secrets.md) (Windows ; Linux et app lancée à vérifier)
- [x] [39 Comparaison de réponses](39-comparaison-reponses.md) (Windows ; Linux et app lancée à vérifier ; gros bodies en flux et snapshots git : voir écarts)
- [x] [40 Mode watch](40-mode-watch.md) (Windows ; Ctrl+C du CLI testé sous Unix ; UI en outil modal)
- [x] [10 Schémas de couleurs, lot 2](10-schemas-couleurs.md#lot-2-p2)
- [x] [12 Rechercher et remplacer](12-arbre-collection.md#lot-p2--rechercher-et-remplacer) (Windows ; app lancée à vérifier)
- [x] [15 Secrets d'équipe `age`](15-secrets.md#lot-p2--secrets-déquipe-age) (Windows ; Linux et app lancée à vérifier ; édition CLI/UI testée)
- [x] [23 Génération de code, lot 2](23-generation-code.md#lot-2-p2) (Windows ; tests d'exécution ignorés pour les runtimes/bibliothèques absents)

Jalon bêta : `pm-compat` ≥ 95 % ; mêmes résultats que Newman sur le corpus ; `ufetch` < 100 Mo ; cas de référence des automatisations (login, pagination, délai, timeout, export CSV) ; merge sans conflit de deux champs différents.

### P3 : protocoles et MCP
- [x] [41 Moteur temps réel](41-moteur-temps-reel.md) (Windows ; débit de l'UI : plan 65)
- [x] [42 WebSocket](42-websocket.md) (Windows)
- [x] [43 SSE](43-sse.md) (Windows)
- [x] [44 Socket.IO](44-socketio.md) (Windows)
- [x] [45 GraphQL avancé](45-graphql-avance.md) (Windows ; débit de l'UI : plan 65)
- [x] [46 SOAP complet](46-soap-complet.md) (Windows)
- [x] [47 gRPC](47-grpc.md) (Windows)
- [x] [48 MQTT](48-mqtt.md)
- [x] [49 HTTP/3 et inspection](49-http3-inspection.md)
- [x] [50 Requêtes LLM](50-requetes-llm.md) (Windows ; Ollama réel à vérifier)
- [x] [51 Client MCP](51-client-mcp.md) (Windows ; Linux à vérifier)
- [x] [52 Serveur MCP](52-serveur-mcp.md) (Windows ; Linux et Claude Desktop à vérifier)

### P4 : cycle de vie des API

Linux : moteur et CLI vérifiés sous Ubuntu 24.04 (WSL) le 24/12/2026 ; l'application elle-même n'y a pas été lancée (WebKitGTK absent).

- [x] [53 OpenAPI/AsyncAPI](53-openapi-spec.md) (Windows et Linux)
- [x] [54 Inférence de schéma et contrats](54-contrats-schemas.md) (Windows et Linux)
- [x] [55 Serveur de mock](55-serveur-mock.md) (Windows et Linux ; 28 000 req/s ou plus)
- [x] [56 Documentation d'API](56-documentation-api.md) (Windows et Linux)
- [x] [57 Planificateur](57-planificateur.md) (Windows et Linux ; runner CI réel : plan 69)
- [x] [58 Flows](58-flows.md) (Windows et Linux ; graphe à disposition calculée, pas de dagre/ELK)
- [x] [59 Visualizer](59-visualizer.md) (Windows et Linux)
- [x] [60 Git : rebase et blame](60-git-rebase-blame.md) (Windows et Linux)
- [x] [42 WebSocket : STOMP](42-websocket.md#lot-p4--stomp) (Windows et Linux ; brokers réels à vérifier)
- [x] [44 Socket.IO : msgpack](44-socketio.md#lot-p4) (Windows et Linux)

### P5 : innovations avancées
- [x] [61 Proxy de capture](61-proxy-capture.md)
- [x] [62 Moteur de charge](62-moteur-charge.md)
- [x] [63 Assistant IA local](63-assistant-ia.md) (désactivé par défaut ; outils MCP, masquage, diffs relus)
- [x] [64 Plugins WASM](64-plugins-wasm.md)
- [x] [46 SOAP : WS-Security avancé](46-soap-complet.md#lot-p5--ws-security-avancé)
- [x] [35 Import Paw et RAML](35-import-export-etendu.md#lot-p5)

### P6 : stabilisation
- [ ] [65 Stabilisation 1.0](65-stabilisation.md)

### P7 : version web
- [x] [66 Web : socle](66-web-socle.md) (cœur de 5,1 Mo servis pour 2,5 visés : voir écarts)
- [x] [67 Web : agent local](67-web-agent.md)
- [x] [68 Web : git](68-web-git.md) (vrais dépôts GitHub et GitLab à vérifier)

### P8 : CI, publication, déploiements
- [ ] [69 CI GitHub Actions](69-ci-github.md)
- [ ] [70 Release et publication](70-release-publication.md)
- [ ] [71 Déploiement du site](71-deploiement-docs.md)
- [ ] [72 Signature et canaux](72-signature-canaux.md)
- [ ] [73 Déploiement web](73-deploiement-web.md)

## Références

- [74 Architecture](74-reference-architecture.md) : stack, threads, cycle d'envoi, conception pour la performance, ADR.
- [75 Qualité, sécurité](75-reference-qualite-performance-securite.md) : stratégie de tests, garantie hors ligne, modèle de sécurité.
- [76 Hors périmètre](76-reference-parite-postman.md) : ce qu'on ne fait pas.