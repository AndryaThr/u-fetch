# 04 : Backend de test (socle)

> Un serveur local **en Node.js**, dans le dépôt (`tests/server/`) et commité avec le code. Il sert de cible à **tous** les tests d'intégration, E2E, de compatibilité et de performance, et s'utilise aussi à la main pendant le développement.
> Ce plan livre le **socle** (serveur, admin, routes de base). Les autres routes arrivent **avec la fonction qu'elles testent** : chaque plan de fonction a une section « Backend de test » et la table du §5 les récapitule.

**Phase :** P0 · **Dépend de :** [01](01-socle-monorepo.md)

## 1. Principes

| Principe | Détail |
|---|---|
| **Grandit avec le produit** | Une PR qui ajoute une fonction ajoute **dans la même PR** les routes nécessaires pour la tester, avec leurs propres tests. Pas de route « pour plus tard » |
| **Local uniquement** | Écoute sur `127.0.0.1`. Aucun appel sortant : il respecte la [garantie hors ligne](75-reference-qualite-performance-securite.md#3-garantie-hors-ligne) |
| **Déterministe** | Données générées à partir d'une graine : mêmes paramètres, mêmes réponses, donc des assertions exactes ||
| **Pilotable** | API d'administration (`/__admin`) : configuration, injection de pannes, journal des requêtes reçues, réinitialisation |
| **Observable** | Le journal horodate chaque requête (ms haute résolution), avec méthode, chemin, headers, body, statut et interruption éventuelle par le client. C'est ainsi qu'on vérifie délais, timeouts et valeurs injectées |
| **Peu de dépendances** | `node:http`, `node:http2`, `node:crypto` d'abord. Un paquet n'est ajouté que pour un protocole qui l'exige (WebSocket, Socket.IO, gRPC, MQTT, GraphQL, SOAP, MCP) |
| **Utilisable à la main** | `npm start` affiche l'URL ; `GET /` liste les routes avec leur description ; le README donne des exemples `curl` |

## 2. Organisation

```
tests/server/
├── package.json            ← "type": "module", Node ≥ 22, scripts start / dev / test
├── README.md               ← routes, identifiants de test, exemples curl, API d'admin
├── src/
│   ├── index.js            ← point d'entrée : lit PORT, HOST et la config, affiche l'URL
│   ├── server.js           ← createTestServer(options) → { listen, close, state }
│   ├── router.js           ← routeur minimal + auto-documentation (GET /)
│   ├── state.js            ← configuration, données, jetons, journal, pannes
│   ├── http.js, body.js    ← utilitaires (réponses, erreurs, parsing des bodies)
│   └── routes/             ← un module par domaine (echo, auth, products, jobs, streams, admin…)
├── certs/                  ← certificats de TEST (CA, serveur, client), clés factices commitées volontairement
└── test/                   ← tests du backend (node:test), lancés par cargo xtask check
```

### Lancement
- **Manuel :** `cd tests/server && npm start` → `u-fetch test server : http://127.0.0.1:4010`.
- **Depuis les tests Rust :** une fixture partagée (`uf-testkit`) lance `node tests/server/src/index.js` avec `PORT=0`, lit l'URL sur la première ligne de stdout, appelle `POST /__admin/reset` avant chaque test et arrête le process à la fin.
- **E2E et banc de performance :** même principe, une instance par job.
- **Vérification :** `npm test` dans `tests/server` fait partie de `cargo xtask check` ; il deviendra un job de la CI avec le plan [69](69-ci-github.md).

### Configuration
Variables d'environnement au démarrage (`PORT`, `HOST`, `TOKEN_TTL_MS`, `PRODUCT_COUNT`, …), modifiables à chaud via `PATCH /__admin/config`.

## 3. API d'administration

Les routes `/__admin/*` ne sont jamais soumises aux pannes, à la latence ni à la limite de débit.

| Route | Effet |
|---|---|
| `GET /__admin/config` / `PATCH /__admin/config` | Lire ou modifier : `tokenTtlMs`, `productCount`, `latencyMs`, `failRate` (probabilité de 503), `rateLimit` (`{ requests, windowMs }` → 429 + `Retry-After`). Clé inconnue ou valeur invalide → 400 |
| `POST /__admin/reset` | Remet la configuration initiale, régénère les données, vide jetons, journal et pannes |
| `GET /__admin/log?path=&since=&limit=` / `DELETE /__admin/log` | Journal : `seq`, `receivedAt`, méthode, chemin, query, headers, body (tronqué à 64 Ko), statut, durée, `aborted` |
| `GET/POST/DELETE /__admin/faults` | Pannes injectées : cible `path` (suffixe `*` pour un préfixe), `method`, `query` ; réponse `status` (+ `body`, `headers`, `delayMs`) ou coupure (`drop: true`) ; `skip: N`, `times: N` (0 = toujours) |

Exemple, simuler l'expiration de la session à la page 37 d'une pagination :
```json
POST /__admin/faults
{ "path": "/products", "query": { "page": "37" }, "status": 401, "times": 1 }
```

## 4. Routes du socle (P0)

| Route | Sert à tester |
|---|---|
| `GET /` (index), `GET /health`, API d'admin complète | Infrastructure de test |
| `ANY /anything/*` : echo de la requête (méthode, URL, query, headers, cookies, body texte ou base64) | Spike libcurl, banc du surcoût d'envoi |
| `ANY /status/:code`, `ANY /delay/:ms` | Timings, timeouts |
| `GET /bytes/:n?seed=` (octets déterministes), `GET /json/large?items=` (JSON en flux) | Spike du visualiseur de gros bodies |

## 5. Récapitulatif des routes ajoutées par les autres plans

| Plan | Routes |
|---|---|
| [13 Éditeur HTTP](13-editeur-requete-http.md) | Echo enrichi (JSON, urlencoded, multipart résumé par taille + SHA-256, binaire), `/get`, `/post`…, `/headers`, `/redirect/:n`, `/redirect-to`, `/drip`, `POST /soap/raw` |
| [14 Variables](14-variables-environnements.md) | `POST /auth/login` (jeton + cookie `session`), `GET /auth/me`, `GET /products?page=&size=` protégé |
| [16 Auth de base](16-auth-base.md) | `/basic-auth/:u/:p`, `/bearer`, `/api-key`, `/digest-auth/:u/:p` |
| [17 Visualiseur](17-visualiseur-reponse.md) | `/gzip`, `/deflate`, `/brotli`, `/html`, `/xml`, `/image/png`, `/pdf` |
| [19 Cookies](19-cookies.md) | `/cookies`, `/cookies/set`, `/cookies/delete` |
| [20 GraphQL de base](20-graphql-base.md) | `POST/GET /graphql` : requêtes, mutations, variables, erreurs partielles, introspection protégée |
| [22 Import/export](22-import-export-socle.md) | `GET /openapi.json` (spec OpenAPI 3.1 du backend lui-même) |
| [26 Scripts](26-scripts-pm.md), [27 Tests](27-tests-assertions.md) | CRUD `/products/:id` avec validation 422 ; réponses variées pour la suite `pm-compat` |
| [28 Auth avancée](28-auth-avancee.md) | OAuth 2 (`/oauth/authorize`, `/oauth/token` tous flux, `/oauth/userinfo`), `POST /auth/refresh`, vérification OAuth 1.0a, SigV4, Hawk, JWT, EdgeGrid |
| [29 Certificats et proxy](29-certificats-proxy.md) | HTTPS avec CA de test, `/mtls`, certificats expiré et autosigné, proxy `CONNECT` authentifié |
| [31](31-automatisations-etapes.md) à [33 Automatisations](33-automatisations-pagination-sorties.md) | Pagination sous 5 formes, `/categories`, jetons à durée réglable, `/jobs` (202 + polling), 429 + `Retry-After`, pannes ciblées |
| [42 WebSocket](42-websocket.md) | `/ws/*` (echo, ticker, auth, jsonrpc, close, flaky, binary, large, flood, compression) |
| [43 SSE](43-sse.md) | `/sse`, `/sse/post`, `/sse/typed`, `/sse/llm`, coupures simulées |
| [44 Socket.IO](44-socketio.md) | Serveurs Socket.IO v2, v3, v4 |
| [45 GraphQL avancé](45-graphql-avance.md) | Subscriptions, upload, APQ, batching, `@defer`, pagination relay |
| [46 SOAP](46-soap-complet.md) | Service SOAP 1.1/1.2 avec WSDL, Faults, WS-Security, MTOM |
| [47 gRPC](47-grpc.md), [48 MQTT](48-mqtt.md) | Service gRPC + reflection ; broker MQTT (aedes) |
| [49 HTTP/3 et inspection](49-http3-inspection.md) | HTTP/2 TLS + ALPN sur port dédié (HTTP/3 : conteneur Docker local) |
| [50 LLM](50-requetes-llm.md), [51 Client MCP](51-client-mcp.md) | LLM factice OpenAI/Anthropic ; serveur MCP factice |
| [54 Contrats](54-contrats-schemas.md), [53 OpenAPI](53-openapi-spec.md) | Variante `/v2/…` qui s'écarte de la spec, spec modifiable, schéma GraphQL v2, réponses hors XSD |
| [42 WebSocket, lot STOMP](42-websocket.md) | Broker STOMP sur WebSocket |
| [61 Proxy de capture](61-proxy-capture.md), [62 Charge](62-moteur-charge.md) | Pages HTML qui appellent l'API ; `GET /load/ok` |

NTLM et Kerberos sont testés contre un conteneur dédié (IIS ou Samba), hors de ce backend. Le banc de débit du moteur de charge vise une cible native (nginx ou petit serveur Rust), le backend Node serait le goulot.

## 6. Identifiants et données de test

| Élément | Valeur |
|---|---|
| Utilisateurs | `demo` / `demo`, `ada` / `lovelace` |
| Clé d'API | `test-api-key` (header `X-Api-Key` ou query `api_key`) |
| Clients OAuth | `test-client` / `test-secret` (confidentiel), `public-client` (public, PKCE obligatoire) |
| Catalogue | `PRODUCT_COUNT` produits (1 234 par défaut, jusqu'à 2 millions) : `id, sku, name, category, price, stock, createdAt` calculés depuis l'id ; 8 catégories |

Ces identifiants sont **factices et publics** ; le backend n'écoute que sur la boucle locale.

## Critères d'acceptation
- [ ] `npm start` démarre le serveur ; `GET /` liste les routes ; le README est à jour.
- [ ] La fixture `uf-testkit` lance et arrête une instance par test Rust, sur un port libre.
- [ ] Chaque route a au moins un test `node:test`, lancé par `cargo xtask check`.
- [ ] Toute entrée invalide donne un 400 explicite, jamais un 500 ; limites de taille appliquées (body ≤ 50 Mo, `bytes` ≤ 100 Mo, journal ≤ 10 000 entrées).
