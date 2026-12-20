# 66 : Version web : socle

**Phase** P7 · **Statut** à faire · **Dépend de** 01 (frontières transport et portabilité), 65 · **Suite** 67 (agent), 68 (git)

## But
La même application dans le navigateur : même `packages/ui`, même format, cœur en WASM dans un Worker, stockage local (OPFS, SQLite WASM), PWA hors ligne, coffre chiffré pour les secrets.

## Limites du navigateur et réponses
| Limite | Réponse |
|---|---|
| CORS | agent local (67) ; mode direct pour les API qui l'autorisent |
| En-têtes interdits (`Cookie`, `Host`, `Origin`, `Content-Length`…), pas de headers au handshake WS | agent |
| Pas de TCP brut (SSH, MQTT TCP, gRPC natif, proxy) | agent |
| TLS non maîtrisé (certificat client, vérification, version HTTP) | agent |
| Timings partiels (Resource Timing) | complets avec l'agent ; approximatifs et signalés en direct |
| Stockage limité, effaçable | `navigator.storage.persist()`, jauge, synchro git et export recommandés |
| Pas de trousseau | coffre chiffré ou délégation à l'agent |

## À construire

| Couche | Web |
|---|---|
| UI | `packages/ui` sans modification |
| Transport | `apps/web/src/transport-wasm.ts` (cœur WASM dans un Web Worker, messages structurés) et `transport-agent.ts` (plan 67) ; choix au démarrage. Seul code propre au web. |
| Cœur | crate `uf-core-wasm` (`wasm-bindgen`) qui expose les mêmes commandes que le desktop : modèle, YAML, variables, import/export, codegen, diff/merge, automatisations, expressions, runner. Les crates portables le permettent déjà (contrôle wasm32 de `cargo xtask check`). |
| Requêtes | mode direct : `fetch`, WebSocket, EventSource derrière le trait `Executor` (plan 30) ; bandeau « mode navigateur : limitations » |
| Scripts | QuickJS en WASM dans un Worker, mêmes bibliothèques (bytecode). **Spike au début du plan** (rquickjs → wasm32, ou `quickjs-emscripten`). |
| Fichiers | OPFS avec la même arborescence YAML ; sous Chromium, vrai dossier (File System Access) partageable avec le desktop. Implémenter `uf_store::storage::Storage` pour les deux. |
| Base locale | SQLite WASM sur OPFS (paquet officiel `@sqlite.org/sqlite-wasm`), même schéma que `uf-db` |
| Paramètres | localStorage (paramètres, état UI), même schéma ; schémas de couleurs personnalisés dans IndexedDB |

- `apps/web/` : Vite, PWA (service worker qui met tout en cache, manifeste et icônes du plan 08), polices de même origine ; polices système seulement si `queryLocalFonts` existe.
- CSP stricte : `connect-src` limité aux cibles choisies et à l'agent ; aucune donnée envoyée au serveur qui héberge l'app.
- Build local : `yarn web:build`, `yarn web:preview` ; `ufetch serve` (67) sert aussi le bundle. Déploiement : plan 73.
- Secrets : coffre IndexedDB chiffré AES-GCM (WebCrypto), clé dérivée d'une phrase de passe (Argon2id en WASM), verrouillage après inactivité, jamais synchronisé ; `.age` déchiffré en WASM ; jetons git et OAuth dans le coffre.

## Budgets web
Premier chargement interactif < 2 s, puis < 500 ms en cache ; JS + WASM initial < 2,5 Mo compressés ; protocoles, QuickJS et éditeurs à la demande. Gros bodies dans OPFS, lus par plages.

## Tests
- Playwright sur `apps/web` : parcours principaux ; même suite que le desktop pour l'UI.
- `pm-compat` et tests d'automatisation avec QuickJS WASM.
- Dossier partagé desktop ↔ web (File System Access) : mêmes résultats de runner.
- Réseau : Playwright intercepte toutes les requêtes ; seuls les hôtes choisis sont contactés.

## Critères d'acceptation
- [ ] UI web et desktop construites depuis le **même package**, sans code propre au web hors du transport.
- [ ] `pm-compat` et les tests des automatisations passent à l'identique avec QuickJS WASM.
- [ ] Le même dossier ouvert dans le desktop et dans le web (File System Access) donne les mêmes résultats de runner.
- [ ] PWA hors ligne ; aucun hôte non choisi contacté (test réseau automatisé).
