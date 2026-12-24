# Référence : architecture

Règle d'or : **l'UI n'est qu'une vue.** Toute logique dans `crates/` (`uf-core` en façade), pour que l'app et le CLI se comportent de la même façon et que tout se teste sans interface.

## Vue d'ensemble
```
UI (webview système : WebView2 / WebKitGTK) — React 19, shadcn/ui, CodeMirror 6, listes virtualisées, aucun état métier
   │ commandes Tauri (petits payloads typés, specta)
   │ Channels (flux : progression, messages temps réel, logs ; regrouper par lots)
   │ protocole uf:// (bodies volumineux, lecture par plages ; identifiants connus du cœur, jamais de chemin)
uf-core (Rust) — store, watcher, index, recherche, vars, auth, scripts (QuickJS), exec (http, ws, sse, grpc,
                 graphql, socketio, mqtt, mcp), runner, load, mock, proxy, convert, codegen, git, docs, db
   ▲ même bibliothèque
ufetch (CLI, binaire unique) : run, import, export, mock, docs, scan, mcp, load, serve…
```

## Stack

| Couche | Choix (version en place) | Notes |
|---|---|---|
| Shell | Tauri 2.13 | fenêtres, dialogues, mises à jour, capabilities |
| UI | React 19 + TypeScript 7 + Vite 8, Yarn 4 | ADR 09 ; SolidJS 1.9 jusqu'au plan 77 |
| Composants | shadcn/ui copiés dans `packages/ui/src/ui/` + Radix | on en est propriétaire (plan 77) |
| Formulaires, tableaux, cache | react-hook-form + zod, TanStack Table, TanStack Query | plan 77 |
| Types IPC | tauri-specta `=2.0.0-rc.30`, specta `=2.0.0-rc.29`, specta-typescript 0.0.16 | `cargo xtask gen` |
| Éditeurs | CodeMirror 6 | extensions maison (variables, `pm.*`) |
| Listes | TanStack Virtual (`@tanstack/react-virtual`) | |
| Styles | Tailwind 4 au-dessus des variables `--uf-color-*` | aucun CSS généré à l'exécution (plan 77, §3) |
| Icônes | Lucide (`lucide-react`, app et site) | registre unique (plans 07, 08) |
| Polices | Inter, JetBrains Mono, IBM Plex Mono, Cascadia Code + autres OFL en WOFF2 ; `fontdb` | |
| Async | Tokio | |
| HTTP | libcurl via `curl` 0.4 (`static-curl static-ssl http2 ntlm`), Schannel sous Windows | HTTP/1.1, HTTP/2, auth, proxys, timings |
| HTTP/3 | `quinn` + `h3` | ADR 14 |
| WebSocket | RFC 6455 et 7692 maison, Tokio + rustls | plan 42, ADR 10 |
| SSE | parser maison sur libcurl en streaming | plan 43 |
| Socket.IO | Engine.IO 3/4 et Socket.IO maison | plan 44, ADR 10 |
| gRPC | `h2` + trames maison, `prost-reflect` + `protox` | plan 47, ADR 12 |
| GraphQL | `apollo-compiler` + `apollo-parser` ; `cm6-graphql` (UI, à la demande) | plans 20, 45 |
| XML / SOAP | `quick-xml` sans DTD + WSDL/XSD maison + `sxd-xpath` | plan 46, ADR 11 |
| MQTT | client maison (3.1.1 et 5) | ADR 13 |
| MCP | `rmcp`, client sur nos transports et serveur | plans 51, 52 |
| LLM | moteur HTTP + lecteur maison, `react-markdown` | plan 50 |
| Scripts | QuickJS via `rquickjs` 0.15 | plan 26 |
| Analyse JS | `oxc` | conversion de dialectes, lint |
| YAML | `saphyr-parser` 0.4 (événements) + émetteur canonique maison | plan 03 |
| Recherche | `nucleo` + SQLite FTS5 | |
| BD locale | `rusqlite` (bundled) | état local uniquement |
| Fichiers | `notify`, `rayon` | |
| Git | `gix` 0.91 (lectures) + CLI `git` (réseau, écritures) | |
| Secrets | `keyring`, `age` | plan 15 |
| Mock / proxy | `hyper` + `axum` ; `hudsucker` | plans 55, 61 |
| Mesures | `hdrhistogram`, criterion 0.8 | |
| CLI | `clap` + profils + schéma généré | plan 34 |
| i18n | Fluent (`fluent-bundle` 0.16, `@fluent/bundle`) | plan 06 |
| Schémas | `schemars` 1.2 (`preserve_order`) | |

## Crates

| Crate | Rôle | Portable (wasm32) | État |
|---|---|:-:|---|
| `uf-model` | types canoniques (IR), Node, record!, order, CoreError ; aucune E/S | oui | fait (format 1) |
| `uf-store` | YAML strict, émetteur, Storage, fichiers, collection ; plus tard index | oui | fait |
| `uf-vars` | portées, templates, dynamiques | oui | vide (plan 14) |
| `uf-exec` | exécution : http, graphql, soap, temps réel, grpc, mqtt, mcp client | non | vide (plan 13) |
| `uf-soap` | XML sans DTD, XSD, WSDL, enveloppes, XPath, MTOM, WS-Security (bases) | oui | fait (plan 46) |
| `uf-proto` | schémas protobuf, messages dynamiques, statut et reflection gRPC | oui | fait (plan 47) |
| `uf-convert` | import/export, codegen, docs, contrats | oui | vide (plan 22) |
| `uf-db` | SQLite global et local, migrations | non | vide (plan 11) |
| `uf-core` | façade : app_info, i18n, body ; assemble tout | non | partiel |
| `uf-testkit` | lance le backend de test pour les tests Rust | non | fait |
| `uf-git` | façade git, diff/merge sémantiques, scan | logique sémantique oui | à créer (plan 11) |
| `uf-script` | QuickJS, pool, shims | non (WASM au plan 66) | à créer (plan 26) |
| `uf-auth` | auth avancées | — | à extraire (plan 28) |
| `uf-runner` | runner, automatisations, expressions, reporters | oui | à créer (plan 30) |
| `uf-mcp`, `uf-mock`, `uf-proxy`, `uf-load` | serveur MCP, mock, proxy, charge | non | plans 52, 55, 61, 62 |

Autres dossiers : `apps/desktop` (Tauri), `apps/cli` (34), `apps/docs` (25), `apps/web` (66), `packages/ui`, `locales/`, `tests/server/`, `tests/corpus/` (22), `bench/`, `xtask/`, `schemas/`, `assets/` (08).

Règles : `uf-model` ne dépend de rien d'interne ; les crates de protocole ne se connaissent pas ; seul `uf-core` assemble ; Tauri seulement dans `apps/desktop` ; pas de crate vide ; dépendance déclarée = utilisée. Les accès plateforme (fichiers, réseau, git natif, SQLite natif, trousseau) passent par une frontière explicite (trait) pour que les crates portables restent wasm32.

## Threads

| Contexte | Contenu | Règle |
|---|---|---|
| Thread UI | rendu | jamais de calcul sur un body ni de parsing |
| Runtime Tokio | store, watcher, git, ws, grpc, mock | |
| Thread curl dédié | une boucle `curl::multi` pour tous les transferts HTTP | connexions réutilisées ; communique par canaux |
| Pool QuickJS (≤ 4) | un runtime par thread (pas `Send`), contexte neuf par exécution | bytecode préchargé, timeout et limite mémoire |
| Rayon | parsing du workspace, formatage et index des gros bodies | |

## Cycle d'un envoi
1. UI → `send(request_id, overrides)` → `exec_id` immédiat.
2. Fusion défauts → collection → dossiers → requête (auth, headers, scripts, variables).
3. Scripts pre-request (pool QuickJS) : peuvent modifier requête et variables.
4. Templates résolus, puis auth appliquée (signatures sur les valeurs finales).
5. Transfert curl ; événements `dns`, `connected`, `tls`, `headers`, `progress`, `done` sur un Channel.
6. Body en mémoire < 1 Mo, sinon fichier temporaire.
7. Scripts post-response et tests.
8. Historique SQLite asynchrone (zstd, plafonné).
9. `done` → l'UI lit le body via `uf://body/{exec_id}?offset=&len=`.
Annulation : `cancel(exec_id)` retire le handle du multi, sans attendre le timeout.

## Conception pour la performance
- **Démarrage** (< 500 ms) : binaire unique ; bundle UI découpé par protocole (chargement à la demande) ; cache d'index SQLite (chemin, mtime, taille, hash) affiché avant vérification puis réconcilié ; pool QuickJS préparé après le premier affichage.
- **Gros workspaces** (10 000 requêtes < 1 s) : parsing parallèle, index compact en mémoire (bodies et scripts à la demande), watcher avec debounce 50 ms et une seule réconciliation par lot.
- **Gros bodies** (500 Mo, 60 fps, RAM < +100 Mo) : disque au-delà de 1 Mo (mmap), index de lignes creux (`uf_core::body::LineIndex`, 1 décalage / 256 lignes), JSON reformaté en flux ; CodeMirror ≤ 5 Mo, visualiseur virtuel au-delà ; recherche, JSONPath, jq et tableau calculés dans le cœur, en flux.
- **Envoi** (< 1 ms de surcoût) : handles réutilisés, pas de JSON intermédiaire, pas de QuickJS sans script.
- **IPC** : commandes = petits payloads typés ; flux = Channel (≈ 48 000 msg/s max : regrouper) ; volumes = `uf://` par plages, sans base64.
- **Mémoire** (< 120 Mo au repos) : historique sur disque ; réponses des onglets inactifs déchargées ; journaux temps réel en tampon circulaire + archive SQLite.

## Décisions (ADR)

| # | Décision | Statut | Preuve / suite |
|---|---|---|---|
| 01 | Tauri 2 plutôt qu'Electron ou une UI native | retenu | risque : écarts WebKitGTK → E2E Windows + Linux |
| 02 | libcurl plutôt que hyper/reqwest | validé sous Windows (8.22 statique, Schannel, nghttp2 1.68, HTTP/2, timings, debug) | NTLM activé par `CFLAGS`, Negotiate par SSPI (Windows) ou la feature `spnego` (Linux), voir plan 28. `bench/src/spikes/http.rs` |
| 03 | QuickJS plutôt que V8 | validé (contexte 76 µs, chai+lodash 3,0 ms, timeout et mémoire OK) | `Module::load` `unsafe` : exception locale commentée dans `uf-script`. `bench/src/spikes/js.rs` |
| 04 | YAML canonique, un fichier par élément, `saphyr-parser` | validé (parse 15 µs, émission 7 µs, 10 000 fichiers 227–275 ms, fuzz 3,4 M entrées) | `crates/uf-store` |
| 05 | gix pour les lectures, CLI `git` pour réseau et écritures | validé (log 50 commits 6–18 ms sur 100 000, parcours 376–467 ms ; pas de push dans gix) | `bench/src/spikes/git.rs` |
| 06 | SolidJS | **remplacé par l'ADR 09** (22/12/2026) | l'écosystème Solid ne suivait plus : Kobalte 2.x exige Solid 2, `shadcn-solid` est sans commit depuis février 2026, et sur Solid 2 `lucide-solid` et `@tanstack/solid-virtual` restent en `^1.x` |
| 07 | SQLite uniquement pour l'état local (`.ufetch/local.db` par collection + base globale utilisateur), jamais de donnée de collection | retenu | |
| 08 | Gros bodies : index creux + `uf://` par fenêtres + visualiseur virtuel | validé pour fluidité et mémoire du cœur (+1,9 Mo) ; webview +110–150 Mo > budget | à reprendre au plan 17 ; `apps/desktop/src-tauri/src/spike.rs`, `apps/desktop/src/spike.ts` |
| 09 | React 19 + shadcn/ui + Radix + Tailwind 4 + TanStack, à la place de SolidJS | retenu | écosystème requis par les plans 58 (Flows) et 59 (Visualizer) ; système de design au lieu de 1 805 lignes de CSS écrites à la main. Coût : ≈ 8 500 lignes de rendu et 23 suites de tests réécrites. Contrepartie : perte de la réactivité fine, absorbée par les barèmes détendus du plan 00 et compensée par une mémoïsation et une virtualisation écrites d'emblée. Exécution : [plan 77](77-refonte-interface.md) |
| 10 | Trames WebSocket et Socket.IO maison | validé sous Windows (compression, v2 à v4, deux transports, 30 000 messages sans perte) | `tungstenite` n'a pas `permessage-deflate` ; `rust_socketio` ne couvre pas Engine.IO 3. WebSocket sur HTTP/2 non couvert. `crates/uf-exec/src/realtime/` |
| 11 | WSDL et XSD maison sur `quick-xml`, XPath par `sxd-xpath` | validé (25 WSDL réels, 175 opérations dont l'enveloppe est valide ; contrôle croisé avec .NET : 258 valides, 0 refusée ; mêmes 41 assertions que SoapUI 5.8.0) | aucune crate ne lit WSDL 1.1 et 2.0 avec leurs schémas. `sxd-xpath` : XPath 1.0 seulement. `crates/uf-soap/` |
| 12 | gRPC sur `h2`, messages par `prost-reflect` et `protox` | validé sous Windows (quatre modes, `.proto` et reflection v1/v1alpha, TLS, proxy, délai) | `tonic` attend des types connus à la compilation et apporte sa propre connexion : le connecteur du moteur temps réel (TLS, proxy) aurait été doublé. `crates/uf-proto/`, `crates/uf-exec/src/realtime/grpc.rs` |
| 13 | Client MQTT maison | validé sous Windows (3.1.1 et 5, trois QoS, TCP, TLS, WebSocket, last will) contre `aedes` | `rumqttc` sépare ses clients v4 et v5 et apporte sa propre connexion : TLS et proxy du moteur temps réel auraient été doublés. `crates/uf-exec/src/realtime/mqtt.rs` |
| 14 | HTTP/3 par `quinn` et `h3`, trames HTTP/2 par les traces de libcurl | validé sous Windows (serveur local, Cloudflare, Google, nghttp2) | libcurl avec QUIC demanderait une autre bibliothèque TLS sur chaque système. `crates/uf-exec/src/http3.rs`, `inspect.rs` |

Ajouter une ligne (ou compléter le statut) à chaque spike des plans 42, 44, 46, 49, 66.

## Points d'extension internes
Traits simples avec plusieurs implémentations réelles dès le départ : `Importer`/`Exporter` (plan 22), `AuthScheme` (16), `CodeGen` (23), `Adapter` temps réel (41). Les plugins WASM (64) exposeront ces traits une fois stables.
