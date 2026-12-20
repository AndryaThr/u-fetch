# Référence : architecture

## 1. Vue d'ensemble

```
┌───────────────────────────── Application desktop (Tauri 2) ─────────────────────────────┐
│                                                                                          │
│  UI (webview système : WebView2 sous Windows / WebKitGTK sous Linux)                     │
│  SolidJS · CodeMirror 6 · listes virtualisées · aucun état métier côté UI                │
│        ▲  commandes Tauri (petits payloads)                                              │
│        │  Channels (flux d'événements : progression, WS, logs)                           │
│        │  protocole uf:// (bodies volumineux, lecture par plages)                        │
│        ▼                                                                                 │
│  ┌──────────────────────────────────── uf-core (Rust) ─────────────────────────────────┐ │
│  │ workspace ─ store (fichiers YAML) ─ watcher ─ index en mémoire ─ recherche floue    │ │
│  │ vars (résolution, templates, faker) ─ auth ─ script (QuickJS, pool de workers)      │ │
│  │ exec : http (libcurl multi) · ws · sse · grpc · graphql · socketio · mqtt · mcp     │ │
│  │ runner ─ load ─ mock ─ proxy ─ convert (import/export) ─ codegen ─ git ─ docs       │ │
│  │ local-db (SQLite : historique, cache d'index, état UI, jetons OAuth)                │ │
│  └─────────────────────────────────────────────────────────────────────────────────────┘ │
└──────────────────────────────────────────────────────────────────────────────────────────┘
                         ▲
                         │ même bibliothèque
                         ▼
               ufetch (CLI, binaire unique) : run · import · export · mock · docs · scan · mcp · load
```

**Règle d'or :** l'UI n'est qu'une vue. Toute la logique métier vit dans `uf-core`, ce qui garantit que l'app et le CLI se comportent de façon identique et que la logique se teste sans interface.

## 2. Stack technique

| Couche | Technologie | Rôle |
|---|---|---|
| Shell | Tauri 2 | Fenêtres, menus, dialogues, mises à jour, permissions (capabilities) |
| UI | SolidJS + TypeScript + Vite | Réactivité fine : seul le nœud concerné est mis à jour, sans diff de DOM virtuel |
| Éditeurs | CodeMirror 6 | Body, scripts, GraphQL, YAML ; extensions maison (variables, autocomplétion `pm.*`) |
| Listes et arbres | TanStack Virtual | Arbre de 10 000+ requêtes, historique, logs WebSocket |
| Styles | CSS natif (variables CSS) | Pas de runtime CSS-in-JS ; jetons de couleurs et de polices ([09](09-parametres.md)) |
| Icônes | **Lucide** (`lucide-solid` dans l'app, `lucide-react` sur le site) | Plan [07](07-identite-visuelle.md) |
| Polices | Inter, JetBrains Mono, IBM Plex Mono, Cascadia Code (défauts) et autres polices SIL OFL, embarquées en WOFF2 ; `fontdb` pour lister les polices système | Plan [07](07-identite-visuelle.md) |
| Runtime async | Tokio | E/S du cœur |
| HTTP | libcurl via `curl` / `curl-sys` (statique, nghttp2, rustls ou TLS natif) | HTTP/1.1 et HTTP/2, toutes les auth, proxys, timings |
| HTTP/3 | `quinn` + `h3` (P3) | libcurl statique sans QUIC est trop compliqué à compiler sur toutes les plateformes |
| WebSocket | `tokio-tungstenite` | Moteur de session temps réel commun à WebSocket, SSE et Socket.IO ([41](41-moteur-temps-reel.md)) |
| SSE | Parser maison au-dessus du pipeline libcurl en streaming | Tous les réglages HTTP s'appliquent |
| Socket.IO | `rust_socketio` ou implémentation du protocole (spike en P3) | Versions 2, 3, 4 ; WebSocket et long-polling |
| gRPC | `tonic` + `prost-reflect` | Messages dynamiques depuis `.proto` ou par reflection |
| GraphQL | `apollo-compiler` + `apollo-parser` (cœur) ; `cm6-graphql` (éditeur, chargé à la demande) | Parsing, validation contre le schéma, introspection ; transport HTTP, WS ou SSE ([45](45-graphql-avance.md)) |
| XML / SOAP | `quick-xml` (entités externes désactivées) + module WSDL/XSD maison (spike en P3) + `sxd-xpath` | Enveloppes, validation XSD, XPath ([46](46-soap-complet.md)) |
| MQTT | `rumqttc` | |
| Scripts | QuickJS via `rquickjs` | Sandbox JS, compatibilité `pm.*` |
| Analyse et réécriture JS | `oxc` | Conversion des scripts pm ↔ bru ↔ insomnia, lint des scripts |
| YAML | à trancher au spike P0 (`saphyr` ou `serde_yaml_ng`) + **émetteur canonique maison** | Format disque |
| Recherche | `nucleo` (recherche floue) + SQLite FTS5 (historique) | |
| BD locale | SQLite via `rusqlite` (bundled) | État local uniquement |
| Fichiers | `notify` (watcher), `rayon` (parsing parallèle) | |
| Git | `gix` (lectures) + CLI `git` (réseau, opérations complexes) | |
| Secrets | `keyring` (trousseau de l'OS), `age` (chiffrement des fichiers partagés) | |
| Mock et proxy | `hyper` + `axum` (mock), `hudsucker` (MITM) | |
| Mesures | `hdrhistogram` | Tests de charge |
| CLI | `clap` + profils JSON/YAML + `schemars` (`profile.schema.json`) | Plan [34](34-cli-profils.md) |
| i18n | Fluent (`fluent-rs` côté cœur et CLI, `@fluent/bundle` côté UI) | en, fr, es ([06](06-i18n.md)) |
| Paramètres | YAML + `settings.schema.json` généré (`schemars`), écran généré depuis le schéma | [09](09-parametres.md) |

## 3. Découpage en crates (workspace Cargo)

```
crates/
  uf-model      Types canoniques (IR), versions du schéma, migrations. Aucune E/S.
  uf-store      Lecture/écriture du format disque, émetteur canonique, watcher, index du workspace
  uf-vars       Portées, résolution, templating {{ }}, variables dynamiques (faker)
  uf-auth       Signatures et flux d'authentification (OAuth1/2, SigV4, Hawk, JWT, EdgeGrid…)
  uf-script     Runtime QuickJS, pool, shims pm/insomnia/bru, bibliothèques précompilées
  uf-exec       Exécution des requêtes : http (curl), graphql, soap, ws, sse, grpc, socketio, mqtt, mcp
  uf-runner     Collection runner, automatisations (étapes, extraction, pagination, délais, sorties fichier),
                langage d'expressions, données d'itération, reporters (cli/json/junit/html)
  uf-convert    Importeurs/exportateurs (un module par format), génération de code
  uf-git        Façade git (gix + CLI), diff et merge sémantiques, scan de secrets
  uf-db         SQLite : historique, cache, jetons ; migrations du schéma local
  uf-mcp        Serveur MCP (rmcp) au-dessus d'uf-core : outils, ressources, prompts, permissions (plan 52)
  uf-mock       Serveur de mock
  uf-proxy      Proxy de capture (P5)
  uf-load       Moteur de charge (P5)
  uf-core       Façade publique : réunit tout le reste ; API utilisée par l'app et le CLI
packages/
  ui/           Interface SolidJS, partagée par le desktop et la version web (plan 66)
apps/
  desktop/      Tauri (src-tauri/ : commandes fines au-dessus d'uf-core) ; embarque packages/ui
  cli/          Binaire `ufetch` (commandes, profils JSON/YAML, plan 34)
  docs/         Site de documentation en/fr/es (plan 25)
  web/          Version web : cœur WASM + packages/ui + service worker (P7, plans 66 à 68)
locales/        Traductions Fluent en/fr/es, partagées par le cœur, le CLI et l'UI (plan 06)
tests/
  server/       Backend de test en Node.js, complété à chaque phase (plan 04)
  corpus/       Exports réels des autres outils (plan 22)
```

**Cœur portable et plateforme** (préparation de la version web, [66](66-web-socle.md)) : `uf-model`, `uf-store` (sur une interface de stockage), `uf-vars`, `uf-convert`, `uf-runner` et la logique sémantique de `uf-git` doivent compiler en `wasm32-unknown-unknown`. Les accès à la plateforme passent par une frontière explicite : système de fichiers, exécution réseau (libcurl…), git natif, SQLite natif, trousseau. `cargo xtask check` le vérifie dès P0 ([01](01-socle-monorepo.md#vérification-locale-cargo-xtask)).

Règles de dépendance :
- `uf-model` ne dépend de rien d'interne.
- Les crates de protocole ne se connaissent pas entre elles.
- Seul `uf-core` assemble l'ensemble.
- Tauri n'apparaît que dans `apps/desktop`.

On démarre avec moins de crates : `model`, `store`, `vars`, `exec`, `convert`, `db`, `core`. Les autres sont extraites quand le code existe. Pas de crate vide « pour plus tard ».

## 4. Modèle d'exécution (threads)

| Contexte | Contenu | Règle |
|---|---|---|
| Thread UI (webview) | Rendu uniquement | Ne fait jamais de calcul sur un body, ni de parsing |
| Runtime Tokio (multi-thread) | Store, watcher, git, ws, grpc, mock | |
| Thread curl dédié | Une boucle `curl::multi` pilote tous les transferts HTTP | Connexions réutilisées entre requêtes ; communique par canaux |
| Pool QuickJS (N = nb de cœurs, ≤ 4) | Un runtime par thread (`rquickjs` n'est pas `Send`) ; un contexte neuf par exécution | Bytecode des bibliothèques préchargé ; timeout et limite mémoire par script |
| Rayon | Parsing du workspace à l'ouverture, formatage et indexation des gros bodies | |

### Cycle de vie d'un envoi

1. L'UI appelle `send(request_id, overrides)` et reçoit un `exec_id` immédiatement.
2. Le cœur fusionne collection → dossier → requête (auth, headers, scripts, variables).
3. Les scripts pre-request s'exécutent (pool QuickJS) et peuvent modifier la requête et les variables.
4. Les templates sont résolus, puis l'auth est appliquée (signatures calculées après la résolution).
5. Le transfert curl démarre. Les événements (`dns`, `connected`, `tls`, `headers`, `progress`, `done`) sont poussés sur un **Channel** Tauri.
6. Le body arrive en mémoire s'il fait moins de 1 Mo, sinon dans un **fichier temporaire** (spill).
7. Les scripts post-response et les tests s'exécutent.
8. L'envoi est écrit dans l'historique SQLite de façon asynchrone (body compressé en zstd, plafond configurable).
9. L'UI reçoit `done` avec les métadonnées et lit le body via `uf://body/{exec_id}?offset=&len=`.

Annulation : `cancel(exec_id)` retire le handle du multi curl, sans attendre la fin du timeout.

## 5. Conception pour la performance

### Démarrage (objectif < 500 ms jusqu'à l'UI interactive)
- Binaire unique, sans runtime à charger (contrairement à Node ou Electron).
- Le bundle UI est découpé par protocole : l'éditeur gRPC n'est chargé qu'à la première ouverture d'une requête gRPC.
- **Cache d'index** dans SQLite : (chemin, mtime, taille, hash) → nœud parsé. À l'ouverture, seuls les fichiers modifiés depuis la dernière fois sont relus. Le cache de l'arbre s'affiche avant la fin de la vérification, puis l'arbre est réconcilié.
- Le pool QuickJS se prépare en tâche de fond après le premier affichage.

### Gros workspaces (objectif : 10 000 requêtes ouvertes en < 1 s à froid)
- Parsing parallèle (rayon), un fichier par requête.
- Index en mémoire compact (ids, noms, méthode, URL). Les bodies et les scripts sont chargés à la demande.
- Le watcher `notify` regroupe les événements (debounce de 50 ms) et ne réindexe que les fichiers touchés. Un `git checkout` de 2 000 fichiers ne provoque qu'une seule réconciliation.

### Gros bodies (objectif : réponse de 500 Mo sans gel, RAM < +100 Mo)
- Body sur disque au-delà de 1 Mo, lu par mmap.
- Le cœur calcule l'**index des lignes** et, pour JSON, une version reformatée en flux (sans arbre complet en mémoire).
- Jusqu'à 5 Mo : CodeMirror classique (coloration, repli de blocs).
- Au-delà de 5 Mo : **visualiseur virtuel maison**. Seules les lignes visibles sont demandées au cœur et colorées côté UI.
- Recherche, JSONPath et jq s'exécutent dans le cœur, en flux, et renvoient des positions.
- La vue tableau est paginée côté cœur.

### Pipeline d'envoi (objectif : surcoût < 1 ms par rapport à `curl` en ligne de commande, hors scripts)
- Handles curl réutilisés (keep-alive, session TLS, cache DNS).
- Pas de JSON intermédiaire entre la résolution et curl.
- Requête sans script = aucun passage par QuickJS.

### IPC
- Commandes Tauri : uniquement des payloads petits et typés (types générés depuis Rust avec `specta` ou `ts-rs`, pour éviter toute dérive entre Rust et TS).
- Flux : `tauri::ipc::Channel` (ordonné, sans polling).
- Données volumineuses : protocole personnalisé `uf://` avec lecture par plages, sans base64 et sans tout charger en mémoire.

### Mémoire (objectif au repos < 120 Mo, workspace de 1 000 requêtes ouvert)
- Historique sur disque, pas en mémoire.
- Onglets inactifs : la réponse est déchargée au-delà de N onglets et relue depuis l'historique au besoin.
- Logs WebSocket : tampon circulaire en mémoire, archivage dans SQLite.

## 6. Décisions d'architecture (ADR)

### ADR-01 : Tauri 2 plutôt qu'Electron ou une UI native
- **Contexte :** la performance est prioritaire, mais l'app a besoin d'éditeurs riches (JSON, JS, GraphQL, YAML) avec coloration, autocomplétion et repli de blocs.
- **Options :**
  - Electron : écosystème parfait, mais ~150 Mo de binaire et une RAM élevée.
  - UI native (GPUI, egui, Slint) : le plus performant, mais tous les éditeurs de code sont à écrire ; l'accessibilité et l'IME sont fragiles.
  - Tauri 2 : webview système, cœur Rust.
- **Décision :** Tauri 2. Tout le calcul lourd est en Rust ; la webview ne fait qu'afficher des vues virtualisées. On atteint les objectifs de RAM et de démarrage tout en gardant CodeMirror.
- **Risques :**
  - Différences entre webviews : WebKitGTK sous Linux est le plus en retard. Réponse : tests E2E sur Windows et Linux dès P0.
  - Rendu de Preview HTML : iframe sandboxée sans scripts par défaut.

### ADR-02 : libcurl plutôt qu'hyper/reqwest
- **Pour :** NTLM, Negotiate/Kerberos, Digest, AWS SigV4, proxys HTTP/HTTPS/SOCKS avec auth, mTLS, timings détaillés (`CURLINFO_*_TIME`), callback de debug pour la vue brute, et une équivalence exacte avec les commandes cURL importées ou exportées. Moteur éprouvé et très rapide. Insomnia l'utilise.
- **Contre :** dépendance C (compilation statique à mettre au point sur Windows et Linux). HTTP/3 n'est pas disponible avec un build statique simple, d'où un chemin `quinn`/`h3` séparé.
- **Décision :** libcurl. Le spike P0 doit valider le build statique sur Windows et Linux, avec les timings et la callback de debug.

### ADR-03 : QuickJS plutôt que V8
- QuickJS : quelques centaines de Ko, contexte créé en moins d'1 ms, sandbox naturelle (aucune API système exposée).
- V8 (deno_core) : JIT plus rapide sur du calcul lourd, mais +30 Mo et un démarrage plus lent. Les scripts d'API sont courts : le temps de démarrage compte plus que le débit.
- Compatibilité : les bibliothèques du sandbox Postman sont compilées une fois en bytecode QuickJS au build, et chargées en lazy au premier `require`.
- **Risque :** une bibliothèque qui dépend d'API Node absentes. Réponse : polyfills ciblés (Buffer, url, querystring, timers) et suite de compatibilité ([qualité](75-reference-qualite-performance-securite.md#2-stratégie-de-tests)).

### ADR-04 : YAML canonique, un fichier par requête
- JSON est valide mais produit des diffs bruyants : chaînes multilignes échappées, virgules.
- `.bru` est un format maison ; il faut un parser dédié dans chaque outil tiers.
- TOML est verbeux pour les listes de headers (`[[headers]]`).
- YAML, avec **un sous-ensemble strict et un émetteur canonique** (ordre des clés fixe, blocs `|` pour le multiligne, aucune ancre ni alias), est lisible, se diffe bien et est connu de tous. C'est aussi le choix d'Insomnia v5 et de Yaak.
- Détails dans [03](03-format-fichiers.md).

### ADR-05 : gix pour les lectures, CLI `git` pour le réseau
- Le statut, le diff, le log et la lecture de blobs se font avec `gix` : rapide, en process, sans fork.
- fetch, pull, push et rebase passent par le `git` système. Il gère tout seul les credential helpers, l'agent SSH, la signature GPG/SSH, les hooks et la configuration de l'utilisateur, ce qu'il serait coûteux et fragile de réimplémenter.
- Si `git` est absent : clone et fetch via gix, et invitation à installer git pour pousser. Le spike P0 réévalue le support du push dans gix.

### ADR-06 : SolidJS
- La réactivité fine évite les re-rendus en cascade dans de grands arbres et pendant le streaming de logs.
- Le runtime fait environ 7 Ko. La syntaxe JSX reste familière aux contributeurs React.
- Svelte 5 serait une alternative équivalente. Solid est retenu pour la maturité de son intégration avec les listes virtualisées et CodeMirror.

### ADR-07 : SQLite uniquement pour l'état local
- Historique, cache d'index, jetons OAuth (chiffrés avec une clé conservée dans le trousseau), état de l'UI (onglets ouverts, tailles des panneaux).
- Fichier `.ufetch/local.db` dans le workspace pour ce qui est propre au workspace, et base globale dans le répertoire de données de l'OS. Les deux sont ignorés par git.
- **Aucune donnée de collection n'y est écrite** : on peut la supprimer sans rien perdre d'autre que l'historique.

## 7. Points d'extension internes (sans API publique avant P5)

Des traits Rust simples, avec plusieurs implémentations réelles dès le départ :
- `Importer` / `Exporter` : un module par format.
- `AuthScheme` : un module par type d'auth.
- `CodeGen` : un module par langage.
- `Protocol` : http, ws, grpc…

L'API de plugins WASM (P5) exposera ces mêmes traits, une fois qu'ils seront stables.
