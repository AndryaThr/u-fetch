# 67 : Version web : agent local et relais d'équipe

**Phase** P7 · **Statut** fait · **Dépend de** 34, 66

## But
`ufetch serve` donne à la version web la parité complète avec le desktop (requêtes natives, git SSH, gRPC, MQTT, mTLS, proxy, MCP, trousseau) et sert l'interface web elle-même. Relais d'équipe auto-hébergé en option. **Aucun relais public fourni par le projet.**

## Modes d'exécution
| Mode | Fonctionnement | Couverture |
|---|---|---|
| Direct | `fetch`, WebSocket, EventSource | API avec CORS ; limité |
| Agent local (recommandé) | `ufetch serve` sur `127.0.0.1` ; appairage par jeton affiché dans le terminal ou lien `ufetch://pair?token=` | parité complète, hors ligne |
| Relais d'équipe | `ufetch serve --relay` sur un serveur de l'équipe : authentification, liste d'hôtes autorisés (anti-SSRF), journal | équipes sans agent par poste |

## Parité
| Fonction | Desktop | Web direct | Web + agent |
|---|:-:|:-:|:-:|
| Collections, variables, scripts, tests, automatisations, runner, import/export, codegen, diff | ✅ | ✅ | ✅ |
| API sans CORS, en-têtes interdits, mTLS, proxy, NTLM/Kerberos, version HTTP | ✅ | ❌ | ✅ |
| Timings détaillés | ✅ | partiel | ✅ |
| GraphQL, SOAP | ✅ | si CORS | ✅ |
| WebSocket (headers de handshake), SSE, Socket.IO | ✅ | partiel | ✅ |
| gRPC natif, MQTT TCP | ✅ | gRPC-Web, MQTT sur WS | ✅ |
| Git HTTPS / SSH | ✅ | si CORS / ❌ | ✅ |
| MCP, mock, proxy de capture, charge | ✅ | ❌ | ✅ (exécutés par l'agent) |
| Trousseau de l'OS | ✅ | coffre chiffré | ✅ |

## À construire
- `ufetch serve [--port] [--relay] [--allowed-hosts]` (plan 34) : `axum` ; sert le bundle web (embarqué dans le binaire ou dossier) ; API = mêmes commandes que l'IPC desktop, en HTTP (petits payloads) + WebSocket (flux, équivalent des Channels) + plages pour les bodies (équivalent `uf://`).
- Générer le client TS de l'agent depuis les mêmes types specta que les bindings desktop (une seule source).
- `apps/web/src/transport-agent.ts` : implémentation de `Transport` sur cette API.
- Sécurité : `127.0.0.1` seulement (sauf `--relay`) ; jeton d'appairage aléatoire (comparaison en temps constant) ; vérification d'`Origin` (liste : origine servie par l'agent + origine configurée de la version web) contre le DNS rebinding ; trousseau de l'OS fourni par l'agent.
- Relais : authentification obligatoire (jetons d'équipe ou OIDC du serveur de l'équipe), `allowedHosts` obligatoire, journal des requêtes relayées.
- UI web : en mode direct, échec CORS détecté → proposition d'appairage.

## Tests
- Mode direct : requête vers une API sans CORS → bandeau + proposition d'appairage.
- Avec l'agent : la suite d'intégration du desktop rejouée via le transport agent.
- Page d'une autre origine (serveur de test sur un autre port) : appels refusés (Origin), et sans jeton : refusés.

## Critères d'acceptation
- [x] Le mode direct signale les limitations et propose l'appairage dès qu'une requête échoue pour CORS. *(`apps/web/e2e/direct.test.mjs`)*
- [x] Avec l'agent, les tests d'intégration du desktop passent depuis la version web. *(voir écarts ; `apps/cli/tests/serve.rs`, `apps/web/e2e/agent.test.mjs` et `shared.test.mjs`)*
- [x] Une page d'une autre origine ne peut pas utiliser l'agent (test). *(`another_page_cannot_use_the_agent`)*

## Réalisé
- `crates/uf-app` : les commandes du bureau, sorties de Tauri. Le bureau et l'agent appellent les mêmes, avec les mêmes bindings TypeScript.
- `crates/uf-agent` : interface web embarquée (cœur compressé une fois), WebSocket des commandes, lecture des corps par plages, jeton comparé en temps constant, contrôle de `Host` et d'`Origin`.
- `ufetch serve --relay` : jetons d'équipe et hôtes autorisés obligatoires (les redirections aussi sont contrôlées), journal des requêtes relayées. La page l'utilise pour HTTP et pour git en HTTPS.
- Refus CORS reconnu dans la page, qui propose un agent ou un relais. Guide `apps/docs/content/*/docs/cli/serve.md`.

## Décisions et écarts
- Le bureau n'a pas de suite d'intégration à lui : ses commandes sont celles d'`uf-app`, et leurs tests sont ceux des crates. Ce que l'agent ajoute (le transport) est donc testé à part, puis un même dossier passe par le `ufetch` natif et par la page avec l'agent : même rapport de runner, mêmes fichiers d'automatisation.
- Appairage par un lien `http://127.0.0.1:<port>/#…` au lieu de `ufetch://pair` : il ouvre directement la page, sans protocole à enregistrer dans le système.
- Relais : jetons d'équipe seulement. L'OIDC du plan était une alternative ; un serveur mandataire de l'équipe peut l'ajouter devant.
- Le relais transporte HTTP. WebSocket, gRPC et MQTT demandent l'agent ; la page et la documentation le disent.
- L'agent embarque l'interface et le cœur web : le plafond des installateurs passe à 45 Mo.
